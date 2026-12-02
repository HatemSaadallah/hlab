//! End to end against a fake `codex app-server` written in Python.

use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::agent::codex::{CodexSession, test_config};
use crate::agent::protocol::AgentEvent;
use crate::agent::tools::ASK_USER_TOOL;
use crate::types::PermissionMode;

const FAKE_APP_SERVER: &str = r#"#!/usr/bin/env python3
import json, sys

def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

for line in sys.stdin:
    msg = json.loads(line)
    meth = msg.get("method")
    mid = msg.get("id")
    if meth == "initialize":
        assert msg["params"]["capabilities"]["experimentalApi"] is True
        send({"jsonrpc": "2.0", "id": mid, "result": {"userAgent": "fake"}})
    elif meth == "model/list":
        send({"jsonrpc": "2.0", "id": mid, "result": {"data": [{"id": "gpt-6.1-sol", "isDefault": True, "hidden": False}]}})
    elif meth == "thread/start":
        params = msg["params"]
        assert params["model"] == "gpt-6.1-sol", params
        assert params["sandbox"] == "danger-full-access", params
        assert params["approvalPolicy"] == "never", params
        assert params["dynamicTools"][0]["name"] == "ask_user", params
        send({"jsonrpc": "2.0", "id": mid, "result": {"thread": {"id": "thr_fake_1"}, "model": "gpt-6.1-sol"}})
    elif meth == "turn/start":
        send({"jsonrpc": "2.0", "id": mid, "result": {"turn": {"id": "turn_1", "status": "inProgress"}}})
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
"#;

#[cfg(unix)]
fn write_fake_app_server(dir: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let script = dir.join("fake-codex");
    std::fs::write(&script, FAKE_APP_SERVER).unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&script, perms).unwrap();
    script
}

/// Every event until the agent exits, answering each question with "42".
fn run_until_exit(
    session: &mut CodexSession,
    events: &mpsc::Receiver<AgentEvent>,
) -> Vec<AgentEvent> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        let event = match events.recv_timeout(Duration::from_millis(200)) {
            Ok(event) => event,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if let AgentEvent::Permission(request) = &event {
            session
                .allow(&request.request_id, &json!({ "answer": "42" }))
                .unwrap();
        }
        let exited = matches!(event, AgentEvent::Exited { .. });
        seen.push(event);
        if exited {
            break;
        }
    }
    seen
}

#[cfg(unix)]
#[test]
fn codex_session_completes_handshake_dynamic_tool_and_turn() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = test_config();
    config.codex = write_fake_app_server(dir.path());
    config.project = dir.path().to_path_buf();
    config.permission_mode = PermissionMode::BypassPermissions;
    let (mut session, events) = CodexSession::spawn(&config, || {}).unwrap();
    // Sent before the handshake finishes, so it has to be queued.
    session.send_user("Begin.").unwrap();
    let seen = run_until_exit(&mut session, &events);

    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Init { session_id, model, .. } if session_id == "thr_fake_1" && model == "gpt-6.1-sol"
    )), "{seen:?}");
    assert!(seen.iter().any(|event| matches!(
        event,
        AgentEvent::Permission(request) if request.tool_name == ASK_USER_TOOL
    )));
    assert!(
        seen.iter().any(|event| matches!(
            event,
            AgentEvent::Text { text, .. } if text == "Got: The researcher answered: 42"
        )),
        "{seen:?}"
    );
    let ends: Vec<_> = seen
        .iter()
        .filter(|event| matches!(event, AgentEvent::TurnDone { .. }))
        .collect();
    assert!(
        matches!(
            ends.as_slice(),
            [AgentEvent::TurnDone {
                is_error: false,
                ..
            }]
        ),
        "{ends:?}"
    );
    assert!(
        matches!(seen.last(), Some(AgentEvent::Exited { .. })),
        "{seen:?}"
    );
}
