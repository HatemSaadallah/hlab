//! A done substep in the activity panel: it says it is done (and whether it was checked)
//! and offers to reopen it with the researcher's notes, which sends it back through the
//! independent check.

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::types::Status;

use crate::Studio;

impl Studio {
    pub(super) fn card_status(&self, task: &str) -> Option<Status> {
        let project = self.workspace.project.as_ref()?;
        Some(project.card(task)?.meta.status)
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
