//! One running Codex agent (`codex app-server`), attached to one card or the lead.
//! A reader thread handles the JSON-RPC handshake (`initialize` → optional `model/list` →
//! `thread/start` or `thread/resume`), flushes queued prompts, and turns notifications
//! and server requests into [`AgentEvent`]s.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::protocol::{self, PendingKind, ServerReplyTarget};
use crate::agent::protocol::AgentEvent;
use crate::agent::session::{SessionConfig, Tail, collect_stderr, end_with_parent};
use crate::agent::tools::ASK_TOOL;

struct CodexState {
    stdin: ChildStdin,
    config: SessionConfig,
    next_id: u64,
    init_id: u64,
    model_list_id: Option<u64>,
    thread_req_id: Option<u64>,
    resumed_attempt: bool,
    resolved_model: Option<String>,
    thread_id: Option<String>,
    active_turn_id: Option<String>,
    queued_prompts: VecDeque<String>,
    pending_requests: HashMap<String, ServerReplyTarget>,
}

impl CodexState {
    fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn write_line(&mut self, line: &str) -> std::io::Result<()> {
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()
    }

    fn start_or_resume_thread(&mut self, allow_resume: bool) -> std::io::Result<()> {
        let id = self.alloc_id();
        self.thread_req_id = Some(id);
        let model = self.resolved_model.clone();
        let line = if allow_resume && let Some(thread_id) = self.config.codex_thread_id.clone() {
            self.resumed_attempt = true;
            protocol::thread_resume_request(id, &thread_id, &self.config, model.as_deref())
        } else {
            self.resumed_attempt = false;
            protocol::thread_start_request(id, &self.config, model.as_deref())
        };
        self.write_line(&line)
    }

    fn send_or_queue(&mut self, text: String) -> std::io::Result<()> {
        let Some(thread_id) = self.thread_id.clone() else {
            self.queued_prompts.push_back(text);
            return Ok(());
        };
        if let Some(turn_id) = self.active_turn_id.clone() {
            let id = self.alloc_id();
            let line = protocol::turn_steer_request(id, &thread_id, &turn_id, &text);
            return self.write_line(&line);
        }
        let id = self.alloc_id();
        let effort = self.config.effort;
        let model = self.resolved_model.clone();
        let line = protocol::turn_start_request(id, &thread_id, &text, effort, model.as_deref());
        self.write_line(&line)
    }

    fn flush_next_prompt(&mut self) -> std::io::Result<()> {
        if self.active_turn_id.is_some() || self.thread_id.is_none() {
            return Ok(());
        }
        if let Some(next) = self.queued_prompts.pop_front() {
            self.send_or_queue(next)?;
        }
        Ok(())
    }
}

pub struct CodexSession {
    child: Child,
    state: Arc<Mutex<CodexState>>,
}

impl CodexSession {
    /// Start `codex app-server` and return the session alongside its event receiver.
    pub fn spawn(
        config: &SessionConfig,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<(Self, Receiver<AgentEvent>)> {
        let mut command = Command::new(&config.codex);
        command
            .args(codex_args(config))
            .current_dir(&config.project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        end_with_parent(&mut command);
        let mut child = command.spawn()?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let (sender, events) = mpsc::channel();
        let stderr_tail = collect_stderr(stderr);

        let configured_model = config
            .codex_model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string);
        let mut initial = CodexState {
            stdin,
            config: config.clone(),
            next_id: 1,
            init_id: 1,
            model_list_id: None,
            thread_req_id: None,
            resumed_attempt: false,
            resolved_model: configured_model,
            thread_id: None,
            active_turn_id: None,
            queued_prompts: VecDeque::new(),
            pending_requests: HashMap::new(),
        };
        initial.write_line(&protocol::initialize_request(1))?;
        let state = Arc::new(Mutex::new(initial));
        let reader_state = Arc::clone(&state);
        std::thread::spawn(move || read_events(stdout, reader_state, &sender, &stderr_tail, &wake));
        Ok((CodexSession { child, state }, events))
    }

    pub fn send_user(&mut self, text: &str) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("codex state lock");
        state.send_or_queue(text.to_string())
    }

    pub fn allow(&mut self, request_id: &str, updated_input: &Value) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("codex state lock");
        let Some(target) = state.pending_requests.remove(request_id) else {
            return Ok(());
        };
        let line = match target.kind {
            PendingKind::DynamicTool { tool_name } => {
                let text = if tool_name == ASK_TOOL {
                    let answer = updated_input["answer"].as_str().unwrap_or_default().trim();
                    format!("The researcher answered: {answer}")
                } else {
                    updated_input["result"]
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| updated_input.to_string())
                };
                protocol::dynamic_tool_response(&target.rpc_id, &text, true)
            }
            PendingKind::CommandApproval | PendingKind::FileChangeApproval => {
                protocol::approval_response(&target.rpc_id, true)
            }
            PendingKind::Elicitation => protocol::elicitation_decline(&target.rpc_id),
            PendingKind::Unsupported => {
                protocol::unsupported_error_response(&target.rpc_id, "unsupported")
            }
        };
        state.write_line(&line)
    }

    pub fn deny(&mut self, request_id: &str, message: &str) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("codex state lock");
        let Some(target) = state.pending_requests.remove(request_id) else {
            return Ok(());
        };
        let line = match target.kind {
            PendingKind::DynamicTool { .. } => {
                protocol::dynamic_tool_response(&target.rpc_id, message, false)
            }
            PendingKind::CommandApproval | PendingKind::FileChangeApproval => {
                protocol::approval_response(&target.rpc_id, false)
            }
            PendingKind::Elicitation => protocol::elicitation_decline(&target.rpc_id),
            PendingKind::Unsupported => {
                protocol::unsupported_error_response(&target.rpc_id, "unsupported")
            }
        };
        state.write_line(&line)
    }

    pub fn decline(&mut self, request_id: &str, subtype: &str) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("codex state lock");
        let Some(target) = state.pending_requests.remove(request_id) else {
            return Ok(());
        };
        let line = match target.kind {
            PendingKind::Elicitation => protocol::elicitation_decline(&target.rpc_id),
            _ => protocol::unsupported_error_response(&target.rpc_id, subtype),
        };
        state.write_line(&line)
    }

    pub fn interrupt(&mut self) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("codex state lock");
        let (Some(thread_id), Some(turn_id)) =
            (state.thread_id.clone(), state.active_turn_id.clone())
        else {
            return Ok(());
        };
        let id = state.alloc_id();
        let line = protocol::turn_interrupt_request(id, &thread_id, &turn_id);
        state.write_line(&line)
    }

    pub fn set_model(&mut self, model: &str) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("codex state lock");
        state.resolved_model = (!model.trim().is_empty()).then(|| model.trim().to_string());
        Ok(())
    }
}

impl Drop for CodexSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// CLI arguments for `codex app-server`, attaching `rlab mcp` with `RLAB_HOST=codex`.
pub fn codex_args(config: &SessionConfig) -> Vec<String> {
    let rlab = toml_string(&config.rlab.display().to_string());
    let project = toml_string(&config.project.display().to_string());
    let card = toml_string(&config.card_id);
    vec![
        "app-server".to_string(),
        "-c".to_string(),
        format!("mcp_servers.rlab.command={rlab}"),
        "-c".to_string(),
        "mcp_servers.rlab.args=[\"mcp\"]".to_string(),
        "-c".to_string(),
        format!(
            "mcp_servers.rlab.env={{RLAB_PROJECT={project}, RLAB_CARD={card}, RLAB_HOST=\"codex\"}}"
        ),
    ]
}

fn toml_string(value: &str) -> String {
    toml::Value::String(value.to_string()).to_string()
}

fn read_events(
    stdout: std::process::ChildStdout,
    state: Arc<Mutex<CodexState>>,
    sender: &Sender<AgentEvent>,
    stderr_tail: &Tail,
    wake: &dyn Fn(),
) {
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let events = handle_message(&message, &state);
        let mut emitted = false;
        for event in events {
            emitted = true;
            if sender.send(event).is_err() {
                return;
            }
        }
        if emitted {
            wake();
        }
    }
    let tail = stderr_tail.lock().expect("stderr tail lock");
    let stderr_tail = tail.iter().cloned().collect::<Vec<_>>().join("\n");
    let _ = sender.send(AgentEvent::Exited {
        code: None,
        stderr_tail,
    });
    wake();
}

fn handle_message(message: &Value, state: &Arc<Mutex<CodexState>>) -> Vec<AgentEvent> {
    let method = message.get("method").and_then(Value::as_str);
    let rpc_id = message.get("id");
    match (method, rpc_id) {
        // Server request (both `id` and `method` present).
        (Some(method), Some(id)) => {
            let params = message.get("params").unwrap_or(&Value::Null);
            let (event, target) = protocol::parse_server_request(id.clone(), method, params);
            let req_id = match &event {
                AgentEvent::Permission(request) => Some(request.request_id.clone()),
                AgentEvent::UnsupportedRequest { request_id, .. } => Some(request_id.clone()),
                _ => None,
            };
            if let Some(req_id) = req_id {
                state
                    .lock()
                    .expect("codex state lock")
                    .pending_requests
                    .insert(req_id, target);
            }
            vec![event]
        }
        // Server notification (`method` without `id`).
        (Some(method), None) => {
            let params = message.get("params").unwrap_or(&Value::Null);
            track_turn_state(method, params, state);
            protocol::parse_notification(method, params)
        }
        // Response to a client request (`id` without `method`).
        (None, Some(id)) => handle_response(id, message, state),
        (None, None) => Vec::new(),
    }
}

fn track_turn_state(method: &str, params: &Value, state: &Arc<Mutex<CodexState>>) {
    match method {
        "turn/started" => {
            if let Some(turn_id) = params["turn"]["id"].as_str() {
                state.lock().expect("codex state lock").active_turn_id = Some(turn_id.to_string());
            }
        }
        "turn/completed" => {
            let mut guard = state.lock().expect("codex state lock");
            guard.active_turn_id = None;
            let _ = guard.flush_next_prompt();
        }
        _ => {}
    }
}

fn handle_response(
    id: &Value,
    message: &Value,
    state: &Arc<Mutex<CodexState>>,
) -> Vec<AgentEvent> {
    let Some(num_id) = id.as_u64() else {
        return Vec::new();
    };
    let mut guard = state.lock().expect("codex state lock");
    if let Some(err) = message.get("error") {
        let msg = err["message"]
            .as_str()
            .unwrap_or("Codex request failed")
            .to_string();
        // If resuming a stale thread failed, start a fresh thread once instead of giving up.
        if guard.thread_req_id == Some(num_id) && guard.resumed_attempt {
            guard.config.codex_thread_id = None;
            if let Err(io_err) = guard.start_or_resume_thread(false) {
                return vec![AgentEvent::TurnDone {
                    is_error: true,
                    text: format!("Cannot start Codex thread: {io_err}"),
                    cost_usd: 0.0,
                }];
            }
            return Vec::new();
        }
        return vec![AgentEvent::TurnDone {
            is_error: true,
            text: format!("Codex error: {msg}"),
            cost_usd: 0.0,
        }];
    }
    let result = message.get("result").unwrap_or(&Value::Null);
    if num_id == guard.init_id {
        let _ = guard.write_line(&protocol::initialized_notification());
        if guard.resolved_model.is_some() {
            let _ = guard.start_or_resume_thread(true);
        } else {
            let list_id = guard.alloc_id();
            guard.model_list_id = Some(list_id);
            let _ = guard.write_line(&protocol::model_list_request(list_id));
        }
        return Vec::new();
    }
    if guard.model_list_id == Some(num_id) {
        guard.resolved_model = protocol::default_model_from_list(result);
        let _ = guard.start_or_resume_thread(true);
        return Vec::new();
    }
    if guard.thread_req_id == Some(num_id) {
        let thread_id = result["thread"]["id"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let model = result["model"]
            .as_str()
            .map(str::to_string)
            .or_else(|| guard.resolved_model.clone())
            .unwrap_or_default();
        guard.thread_id = Some(thread_id.clone());
        let _ = guard.flush_next_prompt();
        return vec![AgentEvent::Init {
            session_id: thread_id,
            model,
            api_key_source: "chatgpt".to_string(),
        }];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use serde_json::json;

    use super::*;
    use crate::agent::tools::ASK_USER_TOOL;
    use crate::types::{AgentBackend, Billing, Effort, Model, PermissionMode};

    #[test]
    fn codex_args_attach_rlab_mcp_with_codex_host() {
        let config = SessionConfig {
            agent_backend: AgentBackend::Codex,
            claude: PathBuf::from("claude"),
            codex: PathBuf::from("codex"),
            agy: PathBuf::from("agy"),
            codex_model: None,
            agy_model: None,
            codex_thread_id: None,
            agy_session_id: None,
            rlab: PathBuf::from("/usr/local/bin/rlab"),
            project: PathBuf::from("/proj/my study"),
            card_id: "e0001".into(),
            session_id: "s1".into(),
            resume: false,
            model: Model::Default,
            effort: Effort::Default,
            permission_mode: PermissionMode::AcceptEdits,
            backend: Billing::Subscription,
            mcp_servers: BTreeMap::new(),
            system_prompt: "contract".into(),
        };
        let args = codex_args(&config);
        assert_eq!(args[0], "app-server");
        let joined = args.join(" ");
        assert!(joined.contains("mcp_servers.rlab.command=\"/usr/local/bin/rlab\""));
        assert!(joined.contains("RLAB_HOST=\"codex\""));
        assert!(joined.contains("RLAB_CARD=\"e0001\""));
    }

    #[cfg(unix)]
    #[test]
    fn codex_session_completes_handshake_dynamic_tool_and_turn() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("fake-codex");
        std::fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, sys

def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

for line in sys.stdin:
    msg = json.loads(line)
    meth = msg.get("method")
    mid = msg.get("id")
    if meth == "initialize":
        send({"jsonrpc": "2.0", "id": mid, "result": {"userAgent": "fake"}})
    elif meth == "model/list":
        send({"jsonrpc": "2.0", "id": mid, "result": {"data": [{"id": "gpt-6.1-sol", "isDefault": True, "hidden": False}]}})
    elif meth == "thread/start":
        assert msg["params"]["model"] == "gpt-6.1-sol"
        send({"jsonrpc": "2.0", "id": mid, "result": {"thread": {"id": "thr_fake_1"}, "model": "gpt-6.1-sol"}})
    elif meth == "turn/start":
        send({"jsonrpc": "2.0", "method": "turn/started", "params": {"threadId": "thr_fake_1", "turn": {"id": "turn_1"}}})
        send({"jsonrpc": "2.0", "id": 99, "method": "item/tool/call", "params": {
            "callId": "call_q1", "threadId": "thr_fake_1", "turnId": "turn_1",
            "tool": "ask_user", "arguments": {"question": "Which seed?"}
        }})
    elif mid == 99 and "result" in msg:
        answer = msg["result"]["contentItems"][0]["text"]
        send({"jsonrpc": "2.0", "method": "item/completed", "params": {
            "threadId": "thr_fake_1", "turnId": "turn_1",
            "item": {"type": "agentMessage", "id": "m1", "text": f"Got: {answer}"}
        }})
        send({"jsonrpc": "2.0", "method": "turn/completed", "params": {
            "threadId": "thr_fake_1", "turn": {"id": "turn_1", "status": "completed"}
        }})
        break
"#,
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let config = SessionConfig {
            agent_backend: AgentBackend::Codex,
            claude: PathBuf::from("claude"),
            codex: script,
            agy: PathBuf::from("agy"),
            codex_model: None,
            agy_model: None,
            codex_thread_id: None,
            agy_session_id: None,
            rlab: PathBuf::from("/bin/rlab"),
            project: dir.path().to_path_buf(),
            card_id: "e0001".into(),
            session_id: "ignored".into(),
            resume: false,
            model: Model::Default,
            effort: Effort::Default,
            permission_mode: PermissionMode::BypassPermissions,
            backend: Billing::Subscription,
            mcp_servers: BTreeMap::new(),
            system_prompt: "contract".into(),
        };
        let (mut session, events) = CodexSession::spawn(&config, || {}).unwrap();
        // Send before handshake finishes to verify queueing works.
        session.send_user("Begin.").unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut saw_init = false;
        let mut saw_reply = String::new();
        let mut saw_done = false;
        while Instant::now() < deadline && !saw_done {
            match events.recv_timeout(Duration::from_millis(200)) {
                Ok(AgentEvent::Init {
                    session_id, model, ..
                }) => {
                    assert_eq!(session_id, "thr_fake_1");
                    assert_eq!(model, "gpt-6.1-sol");
                    saw_init = true;
                }
                Ok(AgentEvent::Permission(request)) => {
                    assert_eq!(request.tool_name, ASK_USER_TOOL);
                    session
                        .allow(&request.request_id, &json!({ "answer": "42" }))
                        .unwrap();
                }
                Ok(AgentEvent::Text { text, .. }) => saw_reply = text,
                Ok(AgentEvent::TurnDone { is_error, .. }) => {
                    assert!(!is_error);
                    saw_done = true;
                }
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        assert!(saw_init, "expected Init event");
        assert!(saw_reply.contains("42"), "got reply: {saw_reply}");
        assert!(saw_done, "expected TurnDone event");
    }
}
