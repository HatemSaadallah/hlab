//! Codex's built-in `request_user_input` tool. Each question goes through the studio's
//! ask flow on its own, and the reply goes back once every question has an answer.

use serde_json::{Map, Value, json};

use super::server_requests::{id_or, permission, result_response, rpc_id_string};
use super::text_field;
use crate::agent::protocol::AgentEvent;
use crate::agent::tools::{ASK_TOOL, ASK_USER_TOOL};

pub(super) const USER_INPUT_METHOD: &str = "item/tool/requestUserInput";

/// One question, as the studio sees it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Question {
    /// The studio's request id for this question.
    pub(super) request_id: String,
    /// Codex's id for the question, which keys its answer.
    pub(super) question_id: String,
    pub(super) event: AgentEvent,
}

/// The answers collected so far for one request.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct UserInputBatch {
    rpc_id: Value,
    unanswered: Vec<String>,
    answers: Map<String, Value>,
}

impl UserInputBatch {
    /// Record one question's answer (`None` when the researcher skipped it). Returns
    /// the reply line once no question is left.
    pub(super) fn answer(&mut self, question_id: &str, answer: Option<&str>) -> Option<String> {
        self.unanswered.retain(|id| id != question_id);
        if let Some(answer) = answer.map(str::trim).filter(|a| !a.is_empty()) {
            self.answers
                .insert(question_id.to_string(), json!({ "answers": [answer] }));
        }
        if !self.unanswered.is_empty() {
            return None;
        }
        let answers = Value::Object(std::mem::take(&mut self.answers));
        Some(result_response(&self.rpc_id, json!({ "answers": answers })))
    }

    /// The key a batch is filed under: its JSON-RPC id.
    pub(super) fn key(&self) -> String {
        rpc_id_string(&self.rpc_id)
    }
}

/// Split a `request_user_input` request into one ask per question.
pub(super) fn user_input_request(rpc_id: Value, params: &Value) -> (Vec<Question>, UserInputBatch) {
    let item_id = id_or(&params["itemId"], rpc_id_string(&rpc_id));
    let questions: Vec<Question> = params["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|question| ask(&item_id, question))
        .collect();
    let batch = UserInputBatch {
        rpc_id,
        unanswered: questions.iter().map(|q| q.question_id.clone()).collect(),
        answers: Map::new(),
    };
    (questions, batch)
}

fn ask(item_id: &str, question: &Value) -> Question {
    let question_id = text_field(&question["id"]);
    let request_id = format!("{item_id}:{question_id}");
    let mut input = Map::new();
    input.insert("question".to_string(), question["question"].clone());
    if let Some(header) = question["header"].as_str().filter(|h| !h.is_empty()) {
        input.insert("header".to_string(), json!(header));
    }
    if question["options"].is_array() {
        input.insert("options".to_string(), question["options"].clone());
    }
    let event = permission(
        request_id.clone(),
        ASK_USER_TOOL.to_string(),
        ASK_TOOL,
        Value::Object(input),
    );
    Question {
        request_id,
        question_id,
        event,
    }
}
