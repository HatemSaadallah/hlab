use serde_json::{Value, json};

use crate::agent::codex::pending::PendingReplies;
use crate::agent::codex::server_requests::Resolution;
use crate::agent::protocol::{AgentEvent, PermissionRequest};
use crate::agent::tools::ASK_USER_TOOL;

const METHOD: &str = "item/tool/requestUserInput";

fn params(questions: Value) -> Value {
    json!({
        "threadId": "thr_1",
        "turnId": "turn_1",
        "itemId": "ui_1",
        "questions": questions,
        "isBlocking": true,
        "autoResolutionMs": null
    })
}

fn asks(events: Vec<AgentEvent>) -> Vec<PermissionRequest> {
    events
        .into_iter()
        .map(|event| match event {
            AgentEvent::Permission(request) => request,
            other => panic!("expected Permission, got {other:?}"),
        })
        .collect()
}

fn answer(text: &str) -> Value {
    json!({ "answer": text })
}

#[test]
fn single_question_goes_through_the_ask_flow_and_is_answered_by_id() {
    let mut pending = PendingReplies::default();
    let questions = json!([{
        "id": "q1", "header": "Dataset", "question": "Which dataset?",
        "isOther": true, "isSecret": false,
        "options": [{ "label": "MNIST", "description": "small" }]
    }]);
    let [request] = asks(pending.register(json!(13), METHOD, &params(questions)))
        .try_into()
        .unwrap();
    assert_eq!(request.tool_name, ASK_USER_TOOL);
    assert_eq!(request.input["question"], "Which dataset?");
    assert_eq!(request.input["header"], "Dataset");
    assert_eq!(request.input["options"][0]["label"], "MNIST");

    let line = pending
        .resolve(&request.request_id, Resolution::Allow(&answer("MNIST")))
        .unwrap();
    let sent: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(sent["id"], 13);
    assert_eq!(
        sent["result"],
        json!({ "answers": { "q1": { "answers": ["MNIST"] } } })
    );
}

#[test]
fn each_question_is_asked_alone_and_the_reply_waits_for_all() {
    let mut pending = PendingReplies::default();
    let questions = json!([
        { "id": "a", "header": "", "question": "Dataset?", "options": null },
        { "id": "b", "header": "", "question": "Seed?", "options": null }
    ]);
    let requests = asks(pending.register(json!(14), METHOD, &params(questions)));
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].input["question"], "Dataset?");
    assert!(requests[0].input.get("header").is_none());
    assert!(requests[0].input.get("options").is_none());

    let first = pending.resolve(&requests[0].request_id, Resolution::Allow(&answer("MNIST")));
    assert_eq!(first, None, "no reply until every question is answered");
    let line = pending
        .resolve(&requests[1].request_id, Resolution::Allow(&answer("7")))
        .unwrap();
    let sent: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(sent["result"]["answers"]["a"]["answers"], json!(["MNIST"]));
    assert_eq!(sent["result"]["answers"]["b"]["answers"], json!(["7"]));
}

#[test]
fn skipped_question_is_left_out_of_the_answers() {
    let mut pending = PendingReplies::default();
    let questions = json!([{ "id": "q1", "question": "Go?" }]);
    let [request] = asks(pending.register(json!(15), METHOD, &params(questions)))
        .try_into()
        .unwrap();
    let line = pending
        .resolve(
            &request.request_id,
            Resolution::Deny("The researcher declined this."),
        )
        .unwrap();
    let sent: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(sent["result"], json!({ "answers": {} }));
    assert_eq!(
        pending.resolve(&request.request_id, Resolution::Allow(&answer("late"))),
        None,
        "a question is answered once"
    );
}

#[test]
fn request_without_questions_is_declined_with_an_error() {
    let mut pending = PendingReplies::default();
    let events = pending.register(json!(16), METHOD, &params(json!([])));
    let [
        AgentEvent::UnsupportedRequest {
            request_id,
            subtype,
        },
    ] = events.as_slice()
    else {
        panic!("expected UnsupportedRequest, got {events:?}");
    };
    let line = pending
        .resolve(request_id, Resolution::Decline(subtype))
        .unwrap();
    let sent: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(sent["error"]["code"], -32601);
}
