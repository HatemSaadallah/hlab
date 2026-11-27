//! The selected substep's live activity, shown read-only under the workflow graph: its
//! status, what its agent did most recently, a note to it, and stop or start.

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::AgentCommand;
use rlab_app::agents::live::LiveSession;
use rlab_core::types::AgentBackend;

use crate::Studio;

/// Most recent activity items shown; the full history stays in the trace.
const FEED_ITEMS: usize = 40;

pub struct StepNote {
    input: Entity<InputState>,
    open: bool,
}

impl StepNote {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        StepNote {
            input: cx.new(|cx| {
                InputState::new(window, cx).placeholder("A note for this substep's agent")
            }),
            open: false,
        }
    }
}

impl Studio {
    /// Selected substep header with its title and a per-substep "Runs on: Claude | Codex" choice.
    pub fn substep_header(&self, task: &str, title: &str, cx: &mut Context<Self>) -> Div {
        let current = self
            .workspace
            .agents
            .live
            .get(task)
            .map(LiveSession::backend)
            .unwrap_or_else(|| self.status_bar.backend_for(task));
        let mut runs_on = div()
            .h_flex()
            .gap_1()
            .items_center()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Runs on"),
            );
        for backend in AgentBackend::ALL {
            let selected = backend == current;
            let task_id = task.to_string();
            let button = Button::new(SharedString::from(format!(
                "substep-runs-on-{}-{}",
                task,
                backend.as_str()
            )))
            .small()
            .label(backend.label());
            let button = if selected { button.primary() } else { button };
            runs_on = runs_on.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.workspace.set_substep_backend(&task_id, backend);
                studio.status_bar.invalidate();
                cx.notify();
            })));
        }
        div()
            .h_flex()
            .flex_wrap()
            .pt_3()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w(px(140.)).text_lg().child(title.to_string()))
            .child(runs_on)
    }

    pub fn substep_feed(&self, task: &str, cx: &mut Context<Self>) -> Div {
        let folded = self.panels.feed;
        let header = self.section_header(
            "feed",
            div().text_sm().child("Activity"),
            folded,
            |panels| panels.feed = !panels.feed,
            cx,
        );
        if folded {
            return div().child(header);
        }
        div()
            .v_flex()
            .gap_2()
            .child(header)
            .child(self.substep_feed_body(task, cx))
    }

    fn substep_feed_body(&self, task: &str, cx: &mut Context<Self>) -> Div {
        let state = self.workspace.agents.state(task);
        let live = self.workspace.agents.live.get(task);
        let running = live.is_some_and(LiveSession::running);
        let is_queued = matches!(state, rlab_app::agents::state::AgentState::Queued);
        let is_idle = matches!(state, rlab_app::agents::state::AgentState::Idle);
        let task_id = task.to_string();
        let continue_button = is_idle.then(|| {
            let task_id = task.to_string();
            Button::new("feed-continue")
                .primary()
                .label("Continue")
                .on_click(cx.listener(move |studio, _, _, cx| {
                    let prompt = studio
                        .workspace
                        .project
                        .as_ref()
                        .and_then(|p| p.card(&task_id))
                        .map(|card| rlab_app::agents::resume_prompt_for(&studio.workspace.root, card))
                        .unwrap_or_else(|| "Continue where you left off.".to_string());
                    studio
                        .workspace
                        .command(&task_id, AgentCommand::StartWith(prompt));
                    cx.notify();
                }))
        });
        let toggle = if is_queued {
            Button::new("feed-cancel-queue")
                .ghost()
                .label("Cancel")
                .on_click(cx.listener(move |studio, _, _, cx| {
                    studio.workspace.command(&task_id, AgentCommand::Stop);
                    cx.notify();
                }))
        } else if running {
            Button::new("feed-stop")
                .ghost()
                .label("Stop")
                .on_click(cx.listener(move |studio, _, _, cx| {
                    studio.workspace.command(&task_id, AgentCommand::Stop);
                    cx.notify();
                }))
        } else {
            Button::new("feed-start")
                .ghost()
                .label("Start")
                .on_click(cx.listener(move |studio, _, _, cx| {
                    studio.workspace.command(&task_id, AgentCommand::Start);
                    cx.notify();
                }))
        };
        let note_button = Button::new("feed-note")
            .label("Note to this step")
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.step_note.open = !studio.step_note.open;
                cx.notify();
            }));
        let mut feed = div()
            .v_flex()
            .gap_2()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(crate::activity::status_card(
                        &state,
                        "Its agent",
                        cx,
                    )))
                    .children(continue_button)
                    .child(note_button)
                    .child(toggle),
            );
        if let Some(check) = self.check_controls(task, cx) {
            feed = feed.child(check);
        }
        if self.step_note.open {
            let task_id = task.to_string();
            feed = feed.child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.step_note.input)))
                    .child(
                        Button::new("feed-note-send")
                            .primary()
                            .label("Send")
                            .on_click(cx.listener(move |studio, _, window, cx| {
                                studio.send_step_note(&task_id, window, cx);
                            })),
                    ),
            );
        }
        let Some(live) = live else {
            return feed.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("No activity yet."),
            );
        };
        let start = live.chat.len().saturating_sub(FEED_ITEMS);
        for (index, item) in live.chat.iter().enumerate().skip(start) {
            if let Some(element) = crate::chat::chat_item(task, index, item, cx) {
                feed = feed.child(element);
            }
        }
        feed
    }

    /// While a substep waits for its check: what the checker is doing, and the choice to
    /// retry or skip it (e.g. when the checker has run out of usage).
    fn check_controls(&self, task: &str, cx: &mut Context<Self>) -> Option<Div> {
        let waiting = self
            .workspace
            .project
            .as_ref()
            .and_then(|project| project.card(task))
            .is_some_and(|card| card.meta.status == rlab_core::types::Status::Check);
        if !waiting {
            return None;
        }
        let theme = cx.theme();
        let error = self.workspace.checks.last_error.get(task).cloned();
        let running = self.workspace.checks.is_running(task);
        let message = match (&error, running) {
            (_, true) => "The independent checker is reviewing this substep.".to_string(),
            (Some(error), false) => format!("The checker could not run: {error}"),
            (None, false) => "Waiting for the independent checker.".to_string(),
        };
        let color = if error.is_some() && !running {
            theme.danger
        } else {
            theme.muted_foreground
        };
        let retry_task = task.to_string();
        let skip_task = task.to_string();
        let mut row = div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(div().flex_1().text_sm().text_color(color).child(message));
        if error.is_some() && !running {
            row = row.child(
                Button::new("check-retry")
                    .label("Retry check")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.workspace.start_check(&retry_task);
                        cx.notify();
                    })),
            );
        }
        row = row.child(
            Button::new("check-skip")
                .ghost()
                .label("Skip the check")
                .on_click(cx.listener(move |studio, _, _, cx| {
                    let reason = studio
                        .workspace
                        .checks
                        .last_error
                        .get(&skip_task)
                        .map_or_else(
                            || "skipped by the researcher".to_string(),
                            |error| format!("the checker could not run ({error})"),
                        );
                    studio.workspace.skip_check(&skip_task, &reason);
                    cx.notify();
                })),
        );
        Some(row)
    }

    fn send_step_note(&mut self, task: &str, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.step_note.input.read(cx).value().trim().to_string();
        if note.is_empty() {
            return;
        }
        let running = self
            .workspace
            .agents
            .live
            .get(task)
            .is_some_and(LiveSession::running);
        let command = if running {
            AgentCommand::Send(note)
        } else {
            AgentCommand::StartWith(note)
        };
        self.workspace.command(task, command);
        self.step_note
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.step_note.open = false;
        cx.notify();
    }
}
