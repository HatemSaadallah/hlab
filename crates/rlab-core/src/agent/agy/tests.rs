//! The AGY driver against a scripted fake `agy acp`, which asserts on what Assay sends.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::AgySession;
use crate::agent::protocol::AgentEvent;
use crate::agent::session::{ASK_USER_TOOL, SessionConfig};
use crate::types::{AgentBackend, Billing, Effort, Model, PermissionMode};

/// Helpers every fake starts with. `next_message` answers `set_mode` / `set_model`
/// itself unless the script asks for them.
const PRELUDE: &str = r#"
import json, socket, sys

def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

def next_message(auto=("session/set_mode", "session/set_model")):
    while True:
        line = sys.stdin.readline()
        if not line:
            sys.exit(0)
        msg = json.loads(line)
        if msg.get("method") in auto:
            reply(msg, {})
            continue
        return msg

def expect(method, auto=("session/set_mode", "session/set_model")):
    msg = next_message(auto)
    assert msg.get("method") == method, (method, msg)
    return msg

def reply(msg, result):
    send({"jsonrpc": "2.0", "id": msg["id"], "result": result})

def fail(msg, code, text):
    send({"jsonrpc": "2.0", "id": msg["id"], "error": {"code": code, "message": text}})

def update(u):
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s", "update": u}})

def say(text):
    update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}})

def initialize():
    msg = expect("initialize")
    assert msg["params"]["clientCapabilities"]["elicitation"]["form"] == {}, msg
    reply(msg, {"protocolVersion": 1})

def new_session(sid="agy_sess_1"):
    msg = expect("session/new")
    reply(msg, {"sessionId": sid, "models": {"currentModelId": "gemini-4-neon-high"}})
    return msg

def ask_permission(rpc_id, name, options=None):
    send({"jsonrpc": "2.0", "id": rpc_id, "method": "session/request_permission", "params": {
        "sessionId": "s",
        "toolCall": {"toolCallId": "tc-" + str(rpc_id), "name": name, "title": "Run " + name,
                     "kind": "other", "rawInput": {"step": "work"}},
        "options": options or [
            {"optionId": "always", "kind": "allow_always"},
            {"optionId": "allow", "kind": "allow_once"},
            {"optionId": "deny", "kind": "reject_once"},
        ]}})

def answer_to(rpc_id):
    msg = next_message()
    assert msg.get("id") == rpc_id and "method" not in msg, (rpc_id, msg)
    return msg
"#;

struct Fake {
    _dir: tempfile::TempDir,
    session: AgySession,
    events: Receiver<AgentEvent>,
}

fn start(script: &str, saved_session: Option<&str>, model: Option<&str>) -> Fake {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fake-agy");
    let source = format!("#!/usr/bin/env python3\n{PRELUDE}\n{script}\n");
    std::fs::write(&path, source).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = config(dir.path().to_path_buf(), path, saved_session, model);
    let (session, events) = spawn_retrying(&config);
    Fake {
        _dir: dir,
        session,
        events,
    }
}

/// Another test forking while this one's script was open for writing makes exec fail
/// with "text file busy" until that child execs; it clears within moments.
fn spawn_retrying(config: &SessionConfig) -> (AgySession, Receiver<AgentEvent>) {
    let mut tries = 0;
    loop {
        match AgySession::spawn(config, || {}) {
            Err(err) if err.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            spawned => return spawned.unwrap(),
        }
    }
}

fn config(
    project: PathBuf,
    agy: PathBuf,
    saved_session: Option<&str>,
    model: Option<&str>,
) -> SessionConfig {
    SessionConfig {
        agent_backend: AgentBackend::Agy,
        claude: PathBuf::from("claude"),
        codex: PathBuf::from("codex"),
        agy,
        codex_model: None,
        agy_model: model.map(str::to_string),
        codex_thread_id: None,
        agy_session_id: saved_session.map(str::to_string),
        rlab: PathBuf::from("/bin/rlab"),
        project,
        card_id: "e0001".into(),
        session_id: String::new(),
        resume: saved_session.is_some(),
        model: Model::Default,
        effort: Effort::Default,
        permission_mode: PermissionMode::AcceptEdits,
        backend: Billing::Subscription,
        mcp_servers: BTreeMap::new(),
        system_prompt: "contract".into(),
        skills: Default::default(),
    }
}

impl Fake {
    /// Events up to and including the first that matches `done`. A fake that exits
    /// first (an assertion failed in it) or a timeout fails the test with what came.
    fn until(&self, done: impl Fn(&AgentEvent) -> bool) -> Vec<AgentEvent> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            match self.events.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => {
                    let finished = done(&event);
                    let exited = matches!(event, AgentEvent::Exited { .. });
                    seen.push(event);
                    if finished {
                        return seen;
                    }
                    assert!(!exited, "the fake exited early: {seen:#?}");
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        panic!("timed out; events so far: {seen:#?}");
    }

    /// Fail if the fake exits with an error (a failed assertion) within a moment.
    fn assert_quiet(&self) {
        let deadline = Instant::now() + Duration::from_millis(400);
        while Instant::now() < deadline {
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(50)) {
                assert!(
                    !matches!(&event, AgentEvent::Exited { stderr_tail, .. } if !stderr_tail.is_empty()),
                    "the fake failed: {event:?}"
                );
            }
        }
    }

    fn until_turn_done(&self) -> Vec<AgentEvent> {
        self.until(|e| matches!(e, AgentEvent::TurnDone { .. }))
    }

    fn permission(&self) -> crate::agent::protocol::PermissionRequest {
        let events = self.until(|e| matches!(e, AgentEvent::Permission(_)));
        match events.last() {
            Some(AgentEvent::Permission(request)) => request.clone(),
            _ => unreachable!(),
        }
    }
}

fn init_session_id(events: &[AgentEvent]) -> Option<&str> {
    events.iter().find_map(|event| match event {
        AgentEvent::Init { session_id, .. } => Some(session_id.as_str()),
        _ => None,
    })
}

fn turn_error(events: &[AgentEvent]) -> Option<bool> {
    events.iter().find_map(|event| match event {
        AgentEvent::TurnDone { is_error, .. } => Some(*is_error),
        _ => None,
    })
}

fn notices(events: &[AgentEvent]) -> Vec<(String, bool)> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::Notice { text, error } => Some((text.clone(), *error)),
            _ => None,
        })
        .collect()
}

mod handshake;
mod live;
mod requests;
