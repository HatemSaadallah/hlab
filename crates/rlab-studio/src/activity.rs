//! How the studio shows what agents are doing: a status card at the top of the agent
//! panel, a pill in the top bar, and a marker on each card in the workflow list.

use gpui_kit::component::progress::Progress;
use gpui_kit::component::shimmer::ShimmerText;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::Agents;
use rlab_app::agents::state::{AgentState, elapsed_label};

/// The colour that stands for a state.
fn tone(state: &AgentState, cx: &App) -> Hsla {
    let theme = cx.theme();
    match state {
        AgentState::Working { .. } => theme.primary,
        AgentState::NeedsYou => theme.warning,
        AgentState::LimitReached => theme.danger,
        AgentState::Idle => theme.success,
        _ => theme.muted_foreground,
    }
}

fn dot(color: Hsla) -> Div {
    div().size(px(8.)).flex_shrink_0().rounded_full().bg(color)
}

/// What the researcher can do in each state, in one line.
fn hint(state: &AgentState, who: &str) -> String {
    match state {
        AgentState::Working { .. } => {
            format!("{who} is working. You can add context or interrupt below.")
        }
        AgentState::NeedsYou => format!("{who} asked something only you can decide. Answer below."),
        AgentState::LimitReached => "Snooze, switch model or use an API key to continue.".into(),
        AgentState::Snoozed { .. } => "It resumes on its own when the limit resets.".into(),
        AgentState::Idle => format!("{who} finished its turn and waits for you."),
        AgentState::Queued => "It starts when a session slot frees up.".into(),
        AgentState::Stopped => "Start it again to continue the same conversation.".into(),
        AgentState::NotStarted if who == "The lead" => {
            "Ask anything about the work, or tell it what to change.".into()
        }
        AgentState::NotStarted => "Its agent has not started yet. Start it, or it starts on its own once its prerequisites pass.".into(),
    }
}

/// The large status card at the top of the agent panel.
pub fn status_card(state: &AgentState, who: &str, cx: &App) -> Div {
    let color = tone(state, cx);
    let muted = cx.theme().muted_foreground;
    let marker = if state.is_working() || *state == AgentState::Queued {
        Spinner::new().color(color).small().into_any_element()
    } else {
        dot(color).into_any_element()
    };
    let headline = if let AgentState::Working { activity, .. } = state {
        ShimmerText::new(activity.clone())
            .id("agent-activity")
            .into_any_element()
    } else {
        div().child(state.headline().to_string()).into_any_element()
    };
    let mut row = div()
        .h_flex()
        .gap_2()
        .items_center()
        .child(marker)
        .child(div().flex_1().min_w_0().font_semibold().child(headline));
    if let AgentState::Working { since, .. } = state {
        row = row.child(
            div()
                .text_xs()
                .text_color(muted)
                .child(elapsed_label(since.elapsed())),
        );
    }
    let mut card = div()
        .v_flex()
        .gap_2()
        .flex_shrink_0()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(color.opacity(0.45))
        .bg(color.opacity(0.08))
        .child(row);
    if state.is_working() {
        card = card.child(Progress::new("agent-progress").loading(true).color(color));
    }
    card.child(div().text_xs().text_color(muted).child(hint(state, who)))
}

/// The top-bar pills: how many agents work, and how many wait for the researcher.
pub fn top_bar_status(agents: &Agents, cx: &App) -> Div {
    let (working, waiting) = agents.summary();
    let theme = cx.theme();
    let pill = |color: Hsla| {
        div()
            .h_flex()
            .gap_2()
            .items_center()
            .px_3()
            .py_1()
            .rounded_full()
            .text_sm()
            .bg(color.opacity(0.14))
            .border_1()
            .border_color(color.opacity(0.4))
    };
    let mut status = div().h_flex().gap_2().items_center();
    if working > 0 {
        let label = if working == 1 {
            "1 agent working".to_string()
        } else {
            format!("{working} agents working")
        };
        status = status.child(
            pill(theme.primary)
                .child(Spinner::new().color(theme.primary).xsmall())
                .child(label),
        );
    }
    if waiting > 0 {
        status = status.child(
            pill(theme.warning)
                .child(dot(theme.warning))
                .child(format!("{waiting} need you")),
        );
    }
    status
}

/// A small marker for a card in the workflow list, or nothing when it has no agent.
pub fn card_marker(state: &AgentState, cx: &App) -> Option<AnyElement> {
    let color = tone(state, cx);
    match state {
        AgentState::Working { .. } | AgentState::Queued => {
            Some(Spinner::new().color(color).xsmall().into_any_element())
        }
        AgentState::NeedsYou | AgentState::LimitReached | AgentState::Idle => {
            Some(dot(color).into_any_element())
        }
        _ => None,
    }
}
