//! Colours and icons shared by every studio panel.

use egui::Color32;
use rlab_core::card::{Kind, Status};
use rlab_core::flow::NodeState;
use rlab_core::playbook::StepKind;
use rlab_core::trace::TraceKind;

pub const CANVAS_BG: Color32 = Color32::from_rgb(22, 24, 28);
pub const NODE_BG: Color32 = Color32::from_rgb(36, 39, 46);
pub const EDGE: Color32 = Color32::from_rgb(80, 86, 98);
pub const TEXT_DIM: Color32 = Color32::from_rgb(150, 156, 168);
pub const SELECTED: Color32 = Color32::WHITE;

pub const GREEN: Color32 = Color32::from_rgb(64, 176, 112);
pub const BLUE: Color32 = Color32::from_rgb(70, 130, 240);
pub const RED: Color32 = Color32::from_rgb(226, 84, 84);
pub const ORANGE: Color32 = Color32::from_rgb(240, 160, 48);
pub const PURPLE: Color32 = Color32::from_rgb(160, 110, 220);
pub const TEAL: Color32 = Color32::from_rgb(56, 178, 172);
pub const GREY: Color32 = Color32::from_rgb(110, 116, 128);

pub fn node_color(state: NodeState) -> Color32 {
    match state {
        NodeState::Pending => GREY,
        NodeState::Active => BLUE,
        NodeState::Done => GREEN,
        NodeState::Failed => RED,
        NodeState::NeedsYou => ORANGE,
        NodeState::Stale => PURPLE,
    }
}

pub fn node_state_name(state: NodeState) -> &'static str {
    match state {
        NodeState::Pending => "pending",
        NodeState::Active => "in progress",
        NodeState::Done => "done",
        NodeState::Failed => "failed",
        NodeState::NeedsYou => "needs you",
        NodeState::Stale => "stale",
    }
}

pub fn status_color(status: Status) -> Color32 {
    match status {
        Status::Plan => GREY,
        Status::Implement => BLUE,
        Status::Check => TEAL,
        Status::Done => GREEN,
        Status::Stale => PURPLE,
        Status::Blocked => RED,
        Status::NeedsYou => ORANGE,
        Status::Abandoned => EDGE,
    }
}

pub fn step_icon(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Work => "✏",
        StepKind::Ask => "❓",
        StepKind::Run => "▶",
        StepKind::Gate => "⬣",
        StepKind::Check => "✔",
    }
}

pub fn step_kind_name(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Work => "agent work",
        StepKind::Ask => "your decision",
        StepKind::Run => "run",
        StepKind::Gate => "gate",
        StepKind::Check => "checker",
    }
}

pub fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Experiment => "🔬",
        Kind::Finetune => "🎯",
        Kind::Eval => "📏",
        Kind::Data => "🗄",
        Kind::Sweep => "🔀",
        Kind::Reproduce => "🔁",
        Kind::Feature => "🛠",
        Kind::Lit => "📄",
    }
}

pub fn event_color(kind: &TraceKind) -> Color32 {
    match kind {
        TraceKind::StepEntered | TraceKind::StepDone => GREY,
        TraceKind::Message { .. } => TEXT_DIM,
        TraceKind::ToolCall { .. } => BLUE,
        TraceKind::FileProduced { .. } => TEAL,
        TraceKind::Gate { passed, .. } | TraceKind::Verdict { passed, .. } => {
            if *passed {
                GREEN
            } else {
                RED
            }
        }
        TraceKind::Question { .. } => ORANGE,
        TraceKind::RunStarted { .. } | TraceKind::RunFinished { .. } => PURPLE,
    }
}

/// `HH:MM` in UTC from epoch milliseconds, good enough for a timeline label.
pub fn clock(ts_ms: u64) -> String {
    let seconds_of_day = (ts_ms / 1000) % 86_400;
    format!(
        "{:02}:{:02} UTC",
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60
    )
}
