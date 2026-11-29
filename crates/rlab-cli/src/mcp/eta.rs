//! `update_eta`: the agent's own estimate of how long its substep has left. It goes into
//! the substep's trace, where the studio reads it for the workflow's ETA.

use rlab_core::project::Project;
use rlab_core::project::trace::{self, TraceEvent, TraceKind};
use serde_json::{Value, json};

use super::{Context, tool_text};

pub const ETA_TOOL: &str = "update_eta";

/// Above this, an estimate is almost certainly a unit mistake (hours or seconds).
const MAX_MINUTES: u64 = 7 * 24 * 60;

const ETA_DESCRIPTION: &str = "Tell the researcher how many minutes of work you think this \
substep has left, until you call complete_step for its last step: your own working time plus \
any runs you still have to start and wait for. Call it when you start, after each run \
finishes, and whenever your estimate changes by more than about a quarter. A rough honest \
number is better than none.";

pub fn eta_tool_definition() -> Value {
    json!({
        "name": ETA_TOOL,
        "description": ETA_DESCRIPTION,
        "inputSchema": {
            "type": "object",
            "properties": {
                "minutes_left": { "type": "integer", "minimum": 0, "description": "Wall-clock minutes until the substep is finished." },
                "note": { "type": "string", "description": "One line on what the time goes to, e.g. '3 seeds x 20 min on the HPC'." }
            },
            "required": ["minutes_left"]
        }
    })
}

pub(super) fn update_eta(context: &Context, params: &Value) -> Value {
    let (Some(root), Some(card_id)) = (&context.project, &context.card) else {
        return tool_text("No card is attached to this session.", true);
    };
    let Some(minutes) = params
        .pointer("/arguments/minutes_left")
        .and_then(Value::as_u64)
    else {
        return tool_text("Give minutes_left as a whole number of minutes.", true);
    };
    if minutes > MAX_MINUTES {
        return tool_text(
            &format!("{minutes} minutes is more than a week: give the estimate in minutes."),
            true,
        );
    }
    let note = params
        .pointer("/arguments/note")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    match record(root, card_id, minutes, note) {
        Ok(()) => tool_text("Estimate recorded; the studio's ETA uses it now.", false),
        Err(err) => tool_text(&format!("Assay could not record the estimate: {err}"), true),
    }
}

fn record(
    root: &std::path::Path,
    card_id: &str,
    minutes: u64,
    note: String,
) -> rlab_core::Result<()> {
    let project = Project::load(root)?;
    let card = project
        .card(card_id)
        .ok_or_else(|| rlab_core::Error::UnknownCard(card_id.to_string()))?;
    let minutes_left = u32::try_from(minutes).expect("bounded by MAX_MINUTES");
    let event = TraceEvent::now(
        card_id,
        &card.meta.step,
        TraceKind::Estimate { minutes_left, note },
    );
    trace::append(&project.trace_path(card_id), &event)
}
