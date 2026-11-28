//! A done substep in the activity panel: it says it is done (and whether it was checked)
//! and offers to reopen it with the researcher's notes, which sends it back through the
//! independent check.

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::live::LiveSession;
use rlab_core::types::{Gate, GateState, Status};

use crate::Studio;

impl Studio {
    pub(super) fn card_status(&self, task: &str) -> Option<Status> {
        let project = self.workspace.project.as_ref()?;
        Some(project.card(task)?.meta.status)
    }

    /// A done substep says so (and whether it was checked) instead of "Stopped".
    pub(super) fn substep_status_card(
        &self,
        task: &str,
        state: &rlab_app::agents::state::AgentState,
        cx: &mut Context<Self>,
    ) -> Div {
        let running = self
            .workspace
            .agents
            .live
            .get(task)
            .is_some_and(LiveSession::running);
        let card = self
            .workspace
            .project
            .as_ref()
            .and_then(|project| project.card(task));
        let Some(card) = card.filter(|card| card.meta.status == Status::Done && !running) else {
            return crate::activity::status_card(state, "Its agent", cx);
        };
        let theme = cx.theme();
        let hint = if card.meta.gates.get(&Gate::G4) == Some(&GateState::Skipped) {
            "Marked done without its independent check. Reopen it to change the work."
        } else {
            "Passed its independent check. Reopen it to change the work; it will be checked again."
        };
        div()
            .v_flex()
            .gap_2()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(theme.success.opacity(0.45))
            .bg(theme.success.opacity(0.08))
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().size(px(8.)).rounded_full().bg(theme.success))
                    .child(div().font_semibold().child("Done")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint),
            )
    }

    pub(super) fn reopen_button(
        &self,
        task: &str,
        running: bool,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        if running || self.card_status(task) != Some(Status::Done) {
            return None;
        }
        Some(
            Button::new("feed-reopen")
                .label("Reopen with notes…")
                .on_click(cx.listener(|studio, _, _, cx| {
                    let opening = !(studio.step_note.open && studio.step_note.reopen);
                    studio.step_note.open = opening;
                    studio.step_note.reopen = opening;
                    cx.notify();
                })),
        )
    }

    /// The note box: a note to the running agent, or what to change when reopening.
    pub(super) fn note_box(&self, task: &str, cx: &mut Context<Self>) -> Div {
        let task_id = task.to_string();
        let reopening = self.step_note.reopen;
        let send = Button::new("feed-note-send")
            .primary()
            .label(if reopening { "Reopen" } else { "Send" })
            .on_click(cx.listener(move |studio, _, window, cx| {
                studio.send_step_note(&task_id, window, cx);
            }));
        let row = div()
            .h_flex()
            .gap_2()
            .child(div().flex_1().child(Input::new(&self.step_note.input)))
            .child(send);
        if !reopening {
            return row;
        }
        div().v_flex().gap_1().child(row).child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(
                    "Say what should change. Its agent picks up its own conversation with this, \
                     and the work goes through the independent check again.",
                ),
        )
    }
}
