//! A conversation restored from a card's trace, for an agent without a live session.

use hlab_app::agents::live::{ChatItem, LiveSession};
use hlab_core::project::trace::{TraceEvent, TraceKind};

fn saved_tool_call(step: &str) -> TraceEvent {
    TraceEvent::now(
        "e1",
        step,
        TraceKind::ToolCall {
            session: "s1".into(),
            uuid: "u1".into(),
            id: None,
            tool: "Bash".into(),
            summary: "pytest".into(),
        },
    )
}

#[test]
fn a_restored_tool_call_claims_no_outcome() {
    let items = LiveSession::replay_items(&[saved_tool_call("implement")]);
    assert!(matches!(
        items.as_slice(),
        [ChatItem::RecordedTool { name, summary }] if name == "Bash" && summary == "pytest"
    ));
}

#[test]
fn restored_history_does_not_name_steps_by_their_ids() {
    let trace = [
        TraceEvent::now("e1", "implement", TraceKind::StepEntered),
        saved_tool_call("implement"),
        TraceEvent::now("e1", "evaluate", TraceKind::StepEntered),
    ];
    let items = LiveSession::replay_items(&trace);
    assert_eq!(items.len(), 1);
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, ChatItem::Notice { .. }))
    );
}

#[test]
fn a_tool_call_with_a_saved_result_keeps_its_failure_output() {
    let trace = [
        TraceEvent::now(
            "e1",
            "work",
            TraceKind::ToolCall {
                session: "s1".into(),
                uuid: "u1".into(),
                id: Some("call-1".into()),
                tool: "mcp__hlab__submit_revision".into(),
                summary: "rev 4".into(),
            },
        ),
        TraceEvent::now(
            "e1",
            "work",
            TraceKind::ToolResult {
                tool_use_id: "call-1".into(),
                output: "kept substep toy-model differs from approved definition".into(),
                is_error: true,
            },
        ),
    ];
    let items = LiveSession::replay_items(&trace);
    assert!(matches!(
        items.as_slice(),
        [ChatItem::Tool {
            result: Some((msg, true)),
            ..
        }] if msg.contains("toy-model")
    ));
}
