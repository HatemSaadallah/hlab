//! Server requests waiting for the researcher, and the replies they get.

use std::collections::HashMap;

use serde_json::Value;

use super::server_requests::{
    Resolution, ServerReplyTarget, answer_of, parse_server_request, reply,
};
use super::user_input::{USER_INPUT_METHOD, UserInputBatch, user_input_request};
use crate::agent::protocol::AgentEvent;

/// Where a `request_user_input` question's answer goes: its batch and question id.
#[derive(Debug, Clone, PartialEq, Eq)]
struct QuestionSlot {
    batch: String,
    question_id: String,
}

#[derive(Debug, Default)]
pub(super) struct PendingReplies {
    targets: HashMap<String, ServerReplyTarget>,
    questions: HashMap<String, QuestionSlot>,
    batches: HashMap<String, UserInputBatch>,
}

impl PendingReplies {
    /// Keep what is needed to answer a server request, and return the events that put
    /// it in front of the researcher.
    pub(super) fn register(
        &mut self,
        rpc_id: Value,
        method: &str,
        params: &Value,
    ) -> Vec<AgentEvent> {
        if method == USER_INPUT_METHOD {
            return self.register_user_input(rpc_id, params);
        }
        self.register_single(rpc_id, method, params)
    }

    fn register_single(&mut self, rpc_id: Value, method: &str, params: &Value) -> Vec<AgentEvent> {
        let (event, target) = parse_server_request(rpc_id, method, params);
        let request_id = match &event {
            AgentEvent::Permission(request) => Some(request.request_id.clone()),
            AgentEvent::UnsupportedRequest { request_id, .. } => Some(request_id.clone()),
            _ => None,
        };
        if let Some(request_id) = request_id {
            self.targets.insert(request_id, target);
        }
        vec![event]
    }

    /// The reply line to send for a resolved request, if it completes one. Unknown ids
    /// were already answered.
    pub(super) fn resolve(&mut self, request_id: &str, resolution: Resolution) -> Option<String> {
        if let Some(target) = self.targets.remove(request_id) {
            return Some(reply(&target, resolution));
        }
        let slot = self.questions.remove(request_id)?;
        let answer = match resolution {
            Resolution::Allow(input) => Some(answer_of(input)),
            Resolution::Deny(_) | Resolution::Decline(_) => None,
        };
        let line = self
            .batches
            .get_mut(&slot.batch)?
            .answer(&slot.question_id, answer)?;
        self.batches.remove(&slot.batch);
        Some(line)
    }

    fn register_user_input(&mut self, rpc_id: Value, params: &Value) -> Vec<AgentEvent> {
        let (questions, batch) = user_input_request(rpc_id.clone(), params);
        if questions.is_empty() {
            // Nothing to ask: let the studio decline it like any request it cannot show.
            return self.register_single(rpc_id, USER_INPUT_METHOD, params);
        }
        let key = batch.key();
        self.batches.insert(key.clone(), batch);
        questions
            .into_iter()
            .map(|question| {
                let slot = QuestionSlot {
                    batch: key.clone(),
                    question_id: question.question_id,
                };
                self.questions.insert(question.request_id, slot);
                question.event
            })
            .collect()
    }
}
