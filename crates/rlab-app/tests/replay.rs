//! A conversation restored from a card's trace, for an agent without a live session.

use rlab_app::agents::live::{ChatItem, LiveSession};
use rlab_core::project::trace::{TraceEvent, TraceKind};

fn saved_tool_call(step: &str) -> TraceEvent {
    TraceEvent::now(
        "e1",
        step,
        TraceKind::ToolCall {
            session: "s1".into(),
            uuid: "u1".into(),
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
