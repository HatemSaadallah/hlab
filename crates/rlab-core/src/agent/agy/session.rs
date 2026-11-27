//! One running Antigravity CLI (`agy acp`) session, attached to one card or the lead.
//! A reader thread handles the ACP handshake (`initialize` → `session/new` or
//! `session/resume` → optional `session/set_mode` & `session/set_model`), buffers
//! streamed text chunks per turn, auto-allows rlab's own workflow MCP tools, and emits
//! [`AgentEvent`]s.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::protocol::{self, PendingPermission};
use crate::agent::protocol::AgentEvent;
use crate::agent::session::{SessionConfig, Tail, collect_stderr, end_with_parent};
use crate::types::PermissionMode;

struct AgyState {
    stdin: ChildStdin,
    config: SessionConfig,
    next_id: u64,
    init_id: u64,
    session_req_id: Option<u64>,
    resumed_attempt: bool,
    session_id: Option<String>,
    active_prompt_id: Option<u64>,
    text_buffer: String,
    text_seq: u64,
    queued_prompts: VecDeque<String>,
    pending_permissions: HashMap<String, PendingPermission>,
}

impl AgyState {
    fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn write_line(&mut self, line: &str) -> std::io::Result<()> {
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()
    }

    fn open_or_resume_session(&mut self, allow_resume: bool) -> std::io::Result<()> {
        let id = self.alloc_id();
        self.session_req_id = Some(id);
        let line = if allow_resume && let Some(sid) = self.config.agy_session_id.clone() {
            self.resumed_attempt = true;
            protocol::session_resume_request(id, &sid, &self.config)
        } else {
            self.resumed_attempt = false;
            protocol::session_new_request(id, &self.config)
        };
        self.write_line(&line)
    }

    fn send_or_queue(&mut self, text: String) -> std::io::Result<()> {
        if self.session_id.is_none() || self.active_prompt_id.is_some() {
            self.queued_prompts.push_back(text);
            return Ok(());
        }
        let sid = self.session_id.clone().expect("checked above");
        let id = self.alloc_id();
        self.active_prompt_id = Some(id);
        let line = protocol::session_prompt_request(id, &sid, &text);
        self.write_line(&line)
    }

    fn flush_next_prompt(&mut self) -> std::io::Result<()> {
        if self.active_prompt_id.is_some() || self.session_id.is_none() {
            return Ok(());
        }
        if let Some(next) = self.queued_prompts.pop_front() {
            self.send_or_queue(next)?;
        }
        Ok(())
    }

    fn take_buffered_text(&mut self) -> Option<AgentEvent> {
        if self.text_buffer.trim().is_empty() {
            self.text_buffer.clear();
            return None;
        }
        self.text_seq += 1;
        let text = std::mem::take(&mut self.text_buffer);
        Some(AgentEvent::Text {
            uuid: format!("agy-msg-{}", self.text_seq),
            text,
        })
    }
}

pub struct AgySession {
    child: Child,
    state: Arc<Mutex<AgyState>>,
}

impl AgySession {
    pub fn spawn(
        config: &SessionConfig,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<(Self, Receiver<AgentEvent>)> {
        let mut command = Command::new(&config.agy);
        command
            .args(agy_args(config))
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

        let mut initial = AgyState {
            stdin,
            config: config.clone(),
            next_id: 1,
            init_id: 1,
            session_req_id: None,
            resumed_attempt: false,
            session_id: None,
            active_prompt_id: None,
            text_buffer: String::new(),
            text_seq: 0,
            queued_prompts: VecDeque::new(),
            pending_permissions: HashMap::new(),
        };
        initial.write_line(&protocol::initialize_request(1))?;
        let state = Arc::new(Mutex::new(initial));
        let reader_state = Arc::clone(&state);
        std::thread::spawn(move || read_events(stdout, reader_state, &sender, &stderr_tail, &wake));
        Ok((AgySession { child, state }, events))
    }

    pub fn send_user(&mut self, text: &str) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("agy state lock");
        state.send_or_queue(text.to_string())
    }

    pub fn allow(&mut self, request_id: &str, _updated_input: &Value) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("agy state lock");
        let Some(pending) = state.pending_permissions.remove(request_id) else {
            return Ok(());
        };
        let line = protocol::permission_response(&pending.rpc_id, &pending.allow_option_id);
        state.write_line(&line)
    }

    pub fn deny(&mut self, request_id: &str, _message: &str) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("agy state lock");
        let Some(pending) = state.pending_permissions.remove(request_id) else {
            return Ok(());
        };
        let line = protocol::permission_response(&pending.rpc_id, &pending.reject_option_id);
        state.write_line(&line)
    }

    pub fn decline(&mut self, request_id: &str, _subtype: &str) -> std::io::Result<()> {
        self.deny(request_id, "Declined")
    }

    pub fn interrupt(&mut self) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("agy state lock");
        let Some(sid) = state.session_id.clone() else {
            return Ok(());
        };
        state.write_line(&protocol::session_cancel_notification(&sid))
    }

    pub fn set_model(&mut self, model: &str) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("agy state lock");
        let trimmed = model.trim();
        state.config.agy_model = (!trimmed.is_empty()).then(|| trimmed.to_string());
        if let Some(sid) = state.session_id.clone()
            && !trimmed.is_empty()
        {
            let id = state.alloc_id();
            let line = protocol::session_set_model_request(id, &sid, trimmed);
            state.write_line(&line)?;
        }
        Ok(())
    }
}

impl Drop for AgySession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn agy_args(config: &SessionConfig) -> Vec<String> {
    let mut args = vec!["acp".to_string()];
    if config.permission_mode == PermissionMode::BypassPermissions {
        args.push("--dangerously-skip-permissions".to_string());
    }
    args
}

fn read_events(
    stdout: std::process::ChildStdout,
    state: Arc<Mutex<AgyState>>,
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

fn handle_message(message: &Value, state: &Arc<Mutex<AgyState>>) -> Vec<AgentEvent> {
    let method = message.get("method").and_then(Value::as_str);
    let rpc_id = message.get("id");
    match (method, rpc_id) {
        (Some("session/request_permission"), Some(id)) => {
            let params = message.get("params").unwrap_or(&Value::Null);
            let (auto_allow, request, pending) = protocol::parse_permission_request(id.clone(), params);
            let mut guard = state.lock().expect("agy state lock");
            if let Some(option_id) = auto_allow {
                let _ = guard.write_line(&protocol::permission_response(&pending.rpc_id, &option_id));
                return Vec::new();
            }
            guard
                .pending_permissions
                .insert(request.request_id.clone(), pending);
            vec![AgentEvent::Permission(request)]
        }
        (Some(method), Some(id)) => vec![AgentEvent::UnsupportedRequest {
            request_id: id.to_string(),
            subtype: method.to_string(),
        }],
        (Some("session/update"), None) => handle_update(&message["params"]["update"], state),
        (None, Some(id)) => handle_response(id, message, state),
        _ => Vec::new(),
    }
}

fn handle_update(update: &Value, state: &Arc<Mutex<AgyState>>) -> Vec<AgentEvent> {
    let kind = update["sessionUpdate"].as_str().unwrap_or_default();
    if kind == "agent_message_chunk" {
        if let Some(chunk) = update["content"]["text"].as_str() {
            state
                .lock()
                .expect("agy state lock")
                .text_buffer
                .push_str(chunk);
        }
        return Vec::new();
    }
    if let Some(tool_event) = protocol::parse_tool_update(update) {
        let mut events = Vec::new();
        if matches!(tool_event, AgentEvent::ToolUse { .. })
            && let Some(text_event) = state.lock().expect("agy state lock").take_buffered_text()
        {
            events.push(text_event);
        }
        events.push(tool_event);
        return events;
    }
    Vec::new()
}

fn handle_response(id: &Value, message: &Value, state: &Arc<Mutex<AgyState>>) -> Vec<AgentEvent> {
    let Some(num_id) = id.as_u64() else {
        return Vec::new();
    };
    let mut guard = state.lock().expect("agy state lock");
    if let Some(err) = message.get("error") {
        let msg = err["message"]
            .as_str()
            .unwrap_or("AGY request failed")
            .to_string();
        if guard.session_req_id == Some(num_id) && guard.resumed_attempt {
            guard.config.agy_session_id = None;
            let _ = guard.open_or_resume_session(false);
            return Vec::new();
        }
        if guard.active_prompt_id == Some(num_id) {
            guard.active_prompt_id = None;
        }
        return vec![AgentEvent::TurnDone {
            is_error: true,
            text: format!("AGY error: {msg}"),
            cost_usd: 0.0,
        }];
    }
    let result = message.get("result").unwrap_or(&Value::Null);
    if num_id == guard.init_id {
        let _ = guard.open_or_resume_session(true);
        return Vec::new();
    }
    if guard.session_req_id == Some(num_id) {
        let sid = result["sessionId"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let configured_model = guard
            .config
            .agy_model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string);
        let model = configured_model.clone().unwrap_or_else(|| {
            result["models"]["currentModelId"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        });
        guard.session_id = Some(sid.clone());
        if let Some(mode) = protocol::mode_id(guard.config.permission_mode) {
            let req = guard.alloc_id();
            let _ = guard.write_line(&protocol::session_set_mode_request(req, &sid, mode));
        }
        if let Some(model_id) = configured_model {
            let req = guard.alloc_id();
            let _ = guard.write_line(&protocol::session_set_model_request(req, &sid, &model_id));
        }
        let _ = guard.flush_next_prompt();
        return vec![AgentEvent::Init {
            session_id: sid,
            model,
            api_key_source: "antigravity".to_string(),
        }];
    }
    if guard.active_prompt_id == Some(num_id) {
        guard.active_prompt_id = None;
        let mut events = Vec::new();
        if let Some(text_event) = guard.take_buffered_text() {
            events.push(text_event);
        }
        events.push(AgentEvent::TurnDone {
            is_error: false,
            text: String::new(),
            cost_usd: 0.0,
        });
        let _ = guard.flush_next_prompt();
        return events;
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::types::{AgentBackend, Billing, Effort, Model};

    #[cfg(unix)]
    #[test]
    fn agy_session_completes_acp_handshake_tool_and_turn() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("fake-agy");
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
        send({"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": 1}})
    elif meth == "session/new":
        send({"jsonrpc": "2.0", "id": mid, "result": {
            "sessionId": "agy_sess_1",
            "models": {"currentModelId": "gemini-4-neon-high"}
        }})
    elif meth in ("session/set_mode", "session/set_model"):
        send({"jsonrpc": "2.0", "id": mid, "result": {}})
    elif meth == "session/prompt":
        send({"jsonrpc": "2.0", "method": "session/update", "params": {
            "sessionId": "agy_sess_1",
            "update": {"sessionUpdate": "tool_call", "toolCallId": "tc1", "name": "mcp_rlab_complete_step", "rawInput": {"step": "work"}}
        }})
        send({"jsonrpc": "2.0", "id": 77, "method": "session/request_permission", "params": {
            "sessionId": "agy_sess_1",
            "toolCall": {"toolCallId": "tc1", "name": "mcp_rlab_complete_step", "rawInput": {"step": "work"}},
            "options": [{"optionId": "allow", "kind": "allow_once"}, {"optionId": "reject", "kind": "reject_once"}]
        }})
    elif mid == 77 and "result" in msg:
        assert msg["result"]["outcome"]["optionId"] == "allow"
        send({"jsonrpc": "2.0", "method": "session/update", "params": {
            "sessionId": "agy_sess_1",
            "update": {"sessionUpdate": "tool_call_update", "toolCallId": "tc1", "name": "mcp_rlab_complete_step", "status": "completed"}
        }})
        send({"jsonrpc": "2.0", "method": "session/update", "params": {
            "sessionId": "agy_sess_1",
            "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "All "}}
        }})
        send({"jsonrpc": "2.0", "method": "session/update", "params": {
            "sessionId": "agy_sess_1",
            "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "done."}}
        }})
        send({"jsonrpc": "2.0", "id": 5, "result": {"stopReason": "end_turn"}})
        break
"#,
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let config = SessionConfig {
            agent_backend: AgentBackend::Agy,
            claude: PathBuf::from("claude"),
            codex: PathBuf::from("codex"),
            agy: script,
            codex_model: None,
            agy_model: Some("gemini-3.8-flash-high".into()),
            codex_thread_id: None,
            agy_session_id: None,
            rlab: PathBuf::from("/bin/rlab"),
            project: dir.path().to_path_buf(),
            card_id: "e0001".into(),
            session_id: String::new(),
            resume: false,
            model: Model::Default,
            effort: Effort::Default,
            permission_mode: PermissionMode::AcceptEdits,
            backend: Billing::Subscription,
            mcp_servers: BTreeMap::new(),
            system_prompt: "contract".into(),
        };
        let (mut session, events) = AgySession::spawn(&config, || {}).unwrap();
        session.send_user("Start.").unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut saw_init = false;
        let mut saw_tool = false;
        let mut saw_text = String::new();
        let mut saw_done = false;
        while Instant::now() < deadline && !saw_done {
            match events.recv_timeout(Duration::from_millis(200)) {
                Ok(AgentEvent::Init {
                    session_id, model, ..
                }) => {
                    assert_eq!(session_id, "agy_sess_1");
                    assert_eq!(model, "gemini-3.8-flash-high");
                    saw_init = true;
                }
                Ok(AgentEvent::ToolUse { name, .. }) => {
                    assert_eq!(name, "mcp__rlab__complete_step");
                    saw_tool = true;
                }
                Ok(AgentEvent::Text { text, .. }) => saw_text = text,
                Ok(AgentEvent::TurnDone { is_error, .. }) => {
                    assert!(!is_error);
                    saw_done = true;
                }
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        assert!(saw_init);
        assert!(saw_tool);
        assert_eq!(saw_text, "All done.");
        assert!(saw_done);
    }
}
