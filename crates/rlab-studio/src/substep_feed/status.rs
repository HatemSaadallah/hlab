//! The status card at the top of a substep's activity: the agent's own state, unless the
//! substep says more: done (and whether it was checked), waiting on its own run, or
//! stopped before finishing even after rlab asked it to carry on.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::live::LiveSession;
use rlab_app::agents::state::AgentState;
use rlab_app::workspace::MAX_NUDGES;
use rlab_core::types::{Gate, GateState, Status};

use crate::Studio;

impl Studio {
    pub(super) fn substep_status_card(
        &self,
        task: &str,
        state: &AgentState,
        cx: &mut Context<Self>,
    ) -> Div {
        let live = self.workspace.agents.live.get(task);
        let running = live.is_some_and(LiveSession::running);
        let card = self
            .workspace
            .project
            .as_ref()
            .and_then(|project| project.card(task));
        let Some(card) = card else {
            return crate::activity::status_card(state, "Its agent", cx);
        };
        let theme = cx.theme().clone();
        if !running && let Some(card_view) = self.settled_card(task, card, state, &theme) {
            return card_view;
        }
        let idle_at_work = *state == AgentState::Idle && card.meta.status == Status::Implement;
        if !idle_at_work {
            return crate::activity::status_card(state, "Its agent", cx);
        }
        let runs = self
            .workspace
            .monitor
            .as_ref()
            .map(|monitor| monitor.running_runs(task).join(", "))
            .unwrap_or_default();
        if !runs.is_empty() {
            let spinner = Spinner::new()
                .color(theme.primary)
                .small()
                .into_any_element();
            let title = format!("Waiting for run {runs} to finish");
            let hint = "rlab tells its agent when the run ends, and it carries on.";
            return plain_card(theme.primary, spinner, title, hint);
        }
        if live.is_some_and(|live| live.nudges >= MAX_NUDGES) {
            let title = "Stopped before finishing its step".to_string();
            let hint = "It ended its turn without finishing, even after rlab asked it to carry on. \
                        Read its last message and tell it what to do.";
            return plain_card(theme.warning, dot(theme.warning), title, hint);
        }
        crate::activity::status_card(state, "Its agent", cx)
    }
}

impl Studio {
    /// What a substep with no running agent is doing, from the substep itself: its agent's
    /// own state ("not started", "stopped") says nothing about a substep that is done,
    /// being checked or blocked.
    fn settled_card(
        &self,
        task: &str,
        card: &rlab_core::project::card::Card,
        state: &AgentState,
        theme: &Theme,
    ) -> Option<Div> {
        let skipped = card.meta.gates.get(&Gate::G4) == Some(&GateState::Skipped);
        let (color, marker, title, hint) = match card.meta.status {
            Status::Done if skipped => (
                theme.success,
                dot(theme.success),
                "Done",
                "Marked done without its independent check. Reopen it to change the work.",
            ),
            Status::Done => (
                theme.success,
                dot(theme.success),
                "Done",
                "Passed its independent check. Reopen it to change the work; it will be checked again.",
            ),
            Status::Check if self.workspace.checks.is_running(task) => (
                theme.info,
                Spinner::new().color(theme.info).small().into_any_element(),
                "Being checked",
                "Its work is done. The independent checker is reviewing it.",
            ),
            Status::Check => (
                theme.info,
                dot(theme.info),
                "Waiting for its check",
                "Its work is done; the independent check has not run yet.",
            ),
            Status::Blocked => (
                theme.warning,
                dot(theme.warning),
                "Blocked",
                "Its agent reported that it cannot go on as planned. Read why below and tell it how to proceed.",
            ),
            Status::NeedsYou => (
                theme.warning,
                dot(theme.warning),
                "Needs you",
                "It is waiting for a decision from you.",
            ),
            Status::Abandoned => (
                theme.muted_foreground,
                dot(theme.muted_foreground),
                "Abandoned",
                "This substep was dropped from the plan.",
            ),
            _ if *state == AgentState::NotStarted && self.workspace.worked_on.contains(task) => (
                theme.muted_foreground,
                dot(theme.muted_foreground),
                "Paused",
                "Its agent worked on this before and is not running now. Start it to continue the same conversation.",
            ),
            _ => return None,
        };
        Some(plain_card(color, marker, title.to_string(), hint))
    }
}

fn dot(color: Hsla) -> AnyElement {
    div()
        .size(px(8.))
        .rounded_full()
        .bg(color)
        .into_any_element()
}

fn plain_card(color: Hsla, marker: AnyElement, title: String, hint: &str) -> Div {
    div()
        .v_flex()
        .gap_2()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(color.opacity(0.45))
        .bg(color.opacity(0.08))
        .child(
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .child(marker)
                .child(div().font_semibold().child(title)),
        )
        .child(div().text_xs().opacity(0.75).child(hint.to_string()))
}
