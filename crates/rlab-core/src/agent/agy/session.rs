//! One running Antigravity CLI (`agy acp`) session, attached to one card or the lead.
//! A reader thread handles the ACP handshake (`initialize` → `session/new`, or
//! `session/resume` falling back to `session/load` → `session/set_mode` &
//! `session/set_model`), buffers streamed text per turn, auto-allows rlab's own MCP
//! tools, and emits [`AgentEvent`]s. Studio tool calls from `rlab mcp` arrive through
//! the [`StudioBridge`].

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::bridge::{BridgeEvent, BridgeReply, StudioBridge};
use super::incoming::handle_message;
use super::protocol;
use super::state::{AgyState, Emitter, INTERRUPTED, Sent, Waiting};
use crate::agent::protocol::{AgentEvent, PermissionRequest};
use crate::agent::session::{SessionConfig, Tail, collect_stderr, end_with_parent};
use crate::agent::tools::prefixed_name;
use crate::types::PermissionMode;

pub struct AgySession {
    child: Child,
    state: Arc<Mutex<AgyState>>,
    /// Kept so the socket lives as long as the session.
    _bridge: Option<StudioBridge>,
}

impl AgySession {
    pub fn spawn(
        config: &SessionConfig,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<(Self, Receiver<AgentEvent>)> {
        let mut child = spawn_agy(config)?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr_tail = collect_stderr(child.stderr.take().expect("stderr is piped"));
        let (sender, events) = mpsc::channel();
        let emitter = Emitter::new(sender, wake);
        let state = Arc::new(Mutex::new(AgyState::new(stdin, config.clone())));

        let mut notices = skipped_server_notices(config);
        let bridge = match listen_for_studio_calls(&state, &emitter) {
            Ok(bridge) => Some(bridge),
            Err(err) => {
                notices.push(bridge_unavailable(&err));
                None
            }
        };
        {
            let mut guard = state.lock().expect("agy state lock");
            guard.studio_socket = bridge.as_ref().map(|b| b.socket().to_path_buf());
            guard.request(Sent::Initialize, protocol::initialize_request)?;
        }
        emitter.emit(notices);
        let reader_state = Arc::clone(&state);
        std::thread::spawn(move || read_events(stdout, &reader_state, &emitter, &stderr_tail));
        let session = AgySession {
            child,
            state,
            _bridge: bridge,
        };
        Ok((session, events))
    }

    pub fn send_user(&mut self, text: &str) -> std::io::Result<()> {
        self.lock().send_or_queue(text.to_string())
    }

    pub fn allow(&mut self, request_id: &str, updated_input: &Value) -> std::io::Result<()> {
        let mut state = self.lock();
        match take_waiting(&mut state, request_id)? {
            Waiting::Permission {
                rpc_id, allow_once, ..
            } => match allow_once {
                Some(option) => {
                    state.write_line(&protocol::permission_selected(&rpc_id, &option, None))
                }
                None => {
                    state.write_line(&protocol::permission_cancelled(&rpc_id))?;
                    Err(std::io::Error::other(
                        "AGY offered no allow-once option, so the call was cancelled",
                    ))
                }
            },
            Waiting::Question { form_id, index } => {
                let answer = updated_input["answer"].as_str().unwrap_or_default();
                state.answer_question(form_id, index, Some(answer.to_string()))
            }
            Waiting::Studio(call) => call.answer(&BridgeReply::Allowed {
                input: updated_input.clone(),
            }),
        }
    }

    /// Refuse a request. ACP permission outcomes carry no text, so the researcher's
    /// reason goes in `_meta`; the bridge passes it to the tool call in full.
    pub fn deny(&mut self, request_id: &str, message: &str) -> std::io::Result<()> {
        let mut state = self.lock();
        match take_waiting(&mut state, request_id)? {
            Waiting::Permission {
                rpc_id,
                reject_once,
                ..
            } => {
                let line = match reject_once {
                    Some(option) => protocol::permission_selected(&rpc_id, &option, Some(message)),
                    None => protocol::permission_cancelled(&rpc_id),
                };
                state.write_line(&line)
            }
            Waiting::Question { form_id, index } => state.answer_question(form_id, index, None),
            Waiting::Studio(call) => call.answer(&BridgeReply::Denied {
                message: message.to_string(),
            }),
        }
    }

    pub fn decline(&mut self, request_id: &str, _subtype: &str) -> std::io::Result<()> {
        self.deny(request_id, "Declined")
    }

    /// Cancel the turn. ACP requires every pending permission request to be answered
    /// `cancelled`; questions and studio calls waiting on the researcher end too.
    pub fn interrupt(&mut self) -> std::io::Result<()> {
        let mut state = self.lock();
        state.cancelling = state.active_prompt.is_some();
        let answered = state.cancel_waiting();
        if let Some(sid) = state.session_id.clone() {
            state.write_line(&protocol::session_cancel_notification(&sid))?;
        }
        answered
    }

    pub fn set_model(&mut self, model: &str) -> std::io::Result<()> {
        let mut state = self.lock();
        let trimmed = model.trim();
        state.config.agy_model = (!trimmed.is_empty()).then(|| trimmed.to_string());
        if let Some(sid) = state.session_id.clone()
            && !trimmed.is_empty()
        {
            state.request(Sent::SetModel(trimmed.to_string()), |id| {
                protocol::session_set_model_request(id, &sid, trimmed)
            })?;
        }
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, AgyState> {
        self.state.lock().expect("agy state lock")
    }
}

impl Drop for AgySession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn_agy(config: &SessionConfig) -> std::io::Result<Child> {
    let mut command = Command::new(&config.agy);
    command
        .args(agy_args(config))
        .current_dir(&config.project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    end_with_parent(&mut command);
    command.spawn()
}

pub fn agy_args(config: &SessionConfig) -> Vec<String> {
    let mut args = vec!["acp".to_string()];
    if config.permission_mode == PermissionMode::BypassPermissions {
        args.push("--dangerously-skip-permissions".to_string());
    }
    args
}

fn take_waiting(state: &mut AgyState, request_id: &str) -> std::io::Result<Waiting> {
    state.waiting.remove(request_id).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("AGY is no longer waiting on request {request_id}"),
        )
    })
}

fn listen_for_studio_calls(
    state: &Arc<Mutex<AgyState>>,
    emitter: &Emitter,
) -> std::io::Result<StudioBridge> {
    let state = Arc::clone(state);
    let emitter = emitter.clone();
    StudioBridge::listen(move |event| {
        let events = match event {
            BridgeEvent::Call { request, call } => {
                let tool_name = prefixed_name(&request.tool);
                let mut guard = state.lock().expect("agy state lock");
                if guard.cancelling {
                    drop(guard);
                    let reply = BridgeReply::Denied {
                        message: INTERRUPTED.to_string(),
                    };
                    if let Err(err) = call.answer(&reply) {
                        emitter.emit(vec![bridge_failed(&err.to_string())]);
                    }
                    return;
                }
                let request_id = guard.wait_for_studio("studio", Waiting::Studio(call));
                vec![AgentEvent::Permission(PermissionRequest {
                    request_id,
                    display_name: tool_name.clone(),
                    tool_name,
                    input: request.arguments,
                })]
            }
            BridgeEvent::Failed(reason) => vec![bridge_failed(&reason)],
        };
        emitter.emit(events);
    })
}

fn bridge_failed(reason: &str) -> AgentEvent {
    AgentEvent::Notice {
        text: format!("A studio tool call from AGY failed: {reason}"),
        error: true,
    }
}

fn bridge_unavailable(err: &std::io::Error) -> AgentEvent {
    AgentEvent::Notice {
        text: format!(
            "rlab could not open its studio bridge ({err}), so AGY's `ask_user` and the \
             lead's substep tools are unavailable; AGY's own questions still reach you."
        ),
        error: true,
    }
}

fn skipped_server_notices(config: &SessionConfig) -> Vec<AgentEvent> {
    config
        .mcp_servers
        .keys()
        .filter(|name| name.as_str() != protocol::RLAB_SERVER && protocol::clashes_with_rlab(name))
        .map(|name| AgentEvent::Notice {
            text: format!(
                "MCP server `{name}` was not given to AGY: its tools would look like rlab's own."
            ),
            error: true,
        })
        .collect()
}

fn read_events(
    stdout: std::process::ChildStdout,
    state: &Mutex<AgyState>,
    emitter: &Emitter,
    stderr_tail: &Tail,
) {
    for line in BufReader::new(stdout).lines() {
        let events = match line {
            Ok(line) if line.trim().is_empty() => continue,
            Ok(line) => match serde_json::from_str::<Value>(&line) {
                Ok(message) => handle_message(&message, &mut state.lock().expect("agy state lock")),
                Err(err) => vec![AgentEvent::Notice {
                    text: format!("AGY sent a line that is not JSON ({err}): {line}"),
                    error: true,
                }],
            },
            Err(err) => {
                emitter.emit(vec![AgentEvent::Notice {
                    text: format!("Could not read from AGY: {err}"),
                    error: true,
                }]);
                break;
            }
        };
        if !emitter.emit(events) {
            return;
        }
    }
    let tail = stderr_tail.lock().expect("stderr tail lock");
    let stderr_tail = tail.iter().cloned().collect::<Vec<_>>().join("\n");
    emitter.emit(vec![AgentEvent::Exited {
        code: None,
        stderr_tail,
    }]);
}
