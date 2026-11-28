//! The selected substep's live activity, shown read-only under the workflow graph: its
//! status, what its agent did most recently, a note to it, and stop or start.

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::live::LiveSession;
use rlab_app::agents::{AgentCommand, FirstPrompt};
use rlab_core::types::{AgentBackend, Status};

use crate::Studio;

mod reopen;
mod status;

/// Added to a message for an agent whose substep passed its check: its work stays as
/// checked unless the researcher reopens it.
const SETTLED_NOTE: &str = "(This substep is done and passed its independent check. \
Answer the researcher without changing its files; if something should change, say so and \
the researcher will reopen it.)";

/// Added to a message for an agent whose substep is being checked.
const CHECKING_NOTE: &str = "(This substep is with the independent checker. Answer the \
researcher without changing its files until the check is done.)";

/// Most recent activity items shown; the full history stays in the trace.
const FEED_ITEMS: usize = 40;

pub struct StepNote {
    input: Entity<InputState>,
    open: bool,
    /// The box reopens a done substep instead of sending a plain note.
    reopen: bool,
}

impl StepNote {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ask this agent something, or tell it what to do")
        });
        cx.subscribe_in(&input, window, |studio, _, event, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event
                && let Some(task) = studio.workspace.selection.card.clone()
            {
                studio.send_step_note(&task, window, cx);
            }
        })
        .detach();
        StepNote {
            input,
            open: false,
            reopen: false,
        }
    }
}

impl Studio {
    /// Selected substep header with its title, a per-substep "Runs on" backend choice, and
    /// a switch that waits for the current turn.
    pub fn substep_header(&self, task: &str, title: &str, cx: &mut Context<Self>) -> Div {
        let live = self.workspace.agents.live.get(task);
        // A stopped agent moves to its configured backend when it next starts.
        let current = live
            .filter(|live| live.running())
            .map_or_else(|| self.backend_to_start(task), LiveSession::backend);
        let pending = live
            .and_then(|live| live.deferred.as_ref())
            .map(|deferred| deferred.describe());
        let mut runs_on = div().h_flex().gap_1().items_center().child(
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
                studio.reload_status_bar();
                cx.notify();
            })));
        }
        let muted = cx.theme().muted_foreground;
        runs_on =
            runs_on.children(pending.map(|note| div().text_xs().text_color(muted).child(note)));
        div()
            .h_flex()
            .flex_wrap()
            .pt_3()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(px(140.))
                    .text_lg()
                    .child(title.to_string()),
            )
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
                    studio.workspace.command(&task_id, AgentCommand::Continue);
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
        let card_status = self.card_status(task);
        // Done or being checked, and no agent running: Start or a plain note would only
        // wake an agent with nothing to do on this step.
        let settled = !running && matches!(card_status, Some(Status::Done | Status::Check));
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
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.substep_status_card(task, &state, cx)),
                    )
                    .children(continue_button)
                    .children((!settled).then_some(toggle))
                    .children(self.reopen_button(task, running, cx)),
            );
        if let Some(check) = self.check_controls(task, cx) {
            feed = feed.child(check);
        }
        let reopening = self.step_note.open && self.step_note.reopen;
        if reopening {
            feed = feed.child(self.note_box(task, cx));
        }
        match live {
            None => {
                feed = feed.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("No activity yet."),
                );
            }
            Some(live) => {
                let start = live.chat.len().saturating_sub(FEED_ITEMS);
                for (index, item) in live.chat.iter().enumerate().skip(start) {
                    if let Some(element) = crate::chat::chat_item(task, index, item, cx) {
                        feed = feed.child(element);
                    }
                }
            }
        }
        // A message for an agent that has not started yet waits; say so, or it looks lost.
        if let Some(FirstPrompt::Researcher(waiting)) = self
            .workspace
            .agents
            .first_prompts
            .get(task)
            .filter(|_| !running)
        {
            let first = waiting.lines().next().unwrap_or_default();
            feed = feed.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Sends when its agent starts: {first}")),
            );
        }
        // The reopen box uses the same input, so the chat box steps aside meanwhile.
        if !reopening {
            feed = feed.child(self.feed_composer(task, cx));
        }
        feed
    }

    /// Ask this substep's agent something or tell it what to do, right under its work.
    fn feed_composer(&self, task: &str, cx: &mut Context<Self>) -> Div {
        let task_id = task.to_string();
        div()
            .h_flex()
            .gap_2()
            .pt_2()
            .child(div().flex_1().child(Input::new(&self.step_note.input)))
            .child(
                Button::new("feed-send")
                    .primary()
                    .label("Send")
                    .on_click(cx.listener(move |studio, _, window, cx| {
                        studio.send_step_note(&task_id, window, cx);
                    })),
            )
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
        // The status card above already says whether it is being checked or waiting.
        let message = match (&error, running) {
            (Some(error), false) => format!("The checker could not run: {error}"),
            _ => String::new(),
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
        if self.step_note.reopen {
            self.workspace.reopen_substep(task, &note);
            self.step_note.reopen = false;
            self.step_note.open = false;
            self.step_note
                .input
                .update(cx, |input, cx| input.set_value("", window, cx));
            cx.notify();
            return;
        }
        let running = self
            .workspace
            .agents
            .live
            .get(task)
            .is_some_and(LiveSession::running);
        let note = match self.card_status(task) {
            Some(Status::Done) => format!("{note}\n\n{SETTLED_NOTE}"),
            Some(Status::Check) => format!("{note}\n\n{CHECKING_NOTE}"),
            _ => note,
        };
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
