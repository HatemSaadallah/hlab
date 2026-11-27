//! Tests for the Codex driver, against its module APIs and a fake app-server.

mod handshake;
mod notifications;
mod server_requests;
mod session;
mod turns;
mod user_input;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver};

use serde_json::{Value, json};

use super::state::{CodexState, LineSender};
use super::test_config;
use crate::agent::protocol::AgentEvent;
use crate::agent::session::SessionConfig;

/// A state machine whose outgoing lines can be read back, already past the handshake
/// when `thread` is set.
struct Harness {
    state: CodexState,
    lines: Receiver<String>,
    /// What the writer thread sets when a write fails.
    writer_broken: Arc<AtomicBool>,
}

impl Harness {
    fn new(config: &SessionConfig) -> Self {
        let (writer, lines) = mpsc::channel();
        let writer_broken = Arc::new(AtomicBool::new(false));
        let writer = LineSender::new(writer, Arc::clone(&writer_broken));
        let mut state = CodexState::new(config, writer);
        state.begin().unwrap();
        Harness {
            state,
            lines,
            writer_broken,
        }
    }

    /// A session with thread `thr_1` open and nothing left to read.
    fn with_thread() -> Self {
        let mut harness = Harness::new(&test_config());
        harness.answer("initialize", &json!({}));
        harness.answer(
            "model/list",
            &json!({ "data": [{ "id": "gpt-6.1-sol", "isDefault": true }] }),
        );
        harness.answer(
            "thread/start",
            &json!({ "thread": { "id": "thr_1" }, "model": "gpt-6.1-sol" }),
        );
        harness
    }

    /// Every line written since the last call, parsed.
    fn sent(&self) -> Vec<Value> {
        self.lines
            .try_iter()
            .map(|line| serde_json::from_str(&line).unwrap())
            .collect()
    }

    /// Find the last request with `method` among the lines sent, and answer it.
    fn answer(&mut self, method: &str, result: &Value) -> Vec<AgentEvent> {
        let id = self.take_request(method)["id"].clone();
        self.state
            .handle_message(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    /// Find the last request with `method` among the lines sent, and fail it.
    fn fail(&mut self, method: &str, message: &str) -> Vec<AgentEvent> {
        let id = self.take_request(method)["id"].clone();
        self.state.handle_message(&json!({
            "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": message }
        }))
    }

    fn notify(&mut self, method: &str, params: &Value) -> Vec<AgentEvent> {
        self.state
            .handle_message(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    fn take_request(&self, method: &str) -> Value {
        self.sent()
            .into_iter()
            .rfind(|line| line["method"] == method)
            .unwrap_or_else(|| panic!("no {method} request was sent"))
    }
}

/// Methods among `lines`, in order.
fn methods(lines: &[Value]) -> Vec<&str> {
    lines
        .iter()
        .filter_map(|line| line["method"].as_str())
        .collect()
}
