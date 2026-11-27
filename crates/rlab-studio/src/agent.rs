//! Conversation and researcher decisions for the selected card.

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::AgentCommand;
use rlab_app::agents::live::{ASK_TOOL, ChatItem, LiveSession, prompt_with_attachments};
use rlab_app::projects;
use rlab_core::agent::PermissionRequest;

use crate::Studio;

impl Studio {
    pub fn agent_panel(&mut self, cx: &mut Context<Self>) -> Div {
        self.follow_chat();
        let planning = self
            .workspace
            .selection
            .card
            .as_deref()
            .and_then(|card| {
                self.workspace
                    .project
                    .as_ref()
                    .and_then(|project| project.card(card))
            })
            .is_some_and(rlab_core::project::plan::is_planning_card);
        let panel = div()
            .v_flex()
            .w(px(380.))
            .flex_shrink_0()
            .h_full()
            .p(self.appearance.padding())
            .gap_3()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(div().text_lg().child(if planning {
                "Workflow planner"
            } else {
                "Substep agent"
            }));
        let Some(card) = self.workspace.selection.card.as_deref() else {
            return panel.child("Select a substep to open its conversation.");
        };
        let live = self.workspace.agents.live.get(card);
        let queued = self.workspace.agents.is_queued(card);
        let running = live.is_some_and(LiveSession::running);
        let status = match live {
            _ if queued => "Waiting for a session slot",
            Some(live) if !live.pending.is_empty() => "Waiting for your response",
            Some(live) if live.limit_hit => "Usage limit reached",
            Some(live) if live.busy => "Working",
            _ if running => "Ready",
            Some(_) => "Stopped",
            None => "Ready to start",
        };
        let mut panel = panel.child(div().flex_shrink_0().text_sm().child(status));
        let mut session_controls = div().v_flex().gap_2().flex_shrink_0();
        if let Some(card_meta) = self.workspace.project.as_ref().and_then(|p| p.card(card))
            && card_meta.meta.kind == rlab_core::project::card::Kind::Sweep
        {
            session_controls = session_controls.child(self.command_button(
                card,
                "Start agents for child tasks",
                || AgentCommand::StartSweep,
                cx,
            ));
        }
        if let Some(live) = live {
            if let Some(usage) = &live.usage {
                session_controls = session_controls.child(crate::limit::usage_meters(usage, cx));
            }
            session_controls = session_controls.child(self.session_choices(card, live, cx));
            if live.limit_hit || live.snooze_until.is_some() {
                session_controls = session_controls.child(self.limit_banner(card, live, cx));
            }
        }
        panel = panel.child(session_controls);
        let mut conversation = div().v_flex().gap_3();
        if let Some(live) = live {
            for item in &live.chat {
                conversation = conversation.child(chat_message(item, cx));
            }
        }
        let panel = panel.child(
            div()
                .id("chat-history")
                .track_scroll(&self.chat_scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(conversation),
        );
        if let Some(request) = live.and_then(|session| session.pending.front()) {
            return panel.child(self.request_form(card, request, cx).flex_shrink_0());
        }
        if queued {
            return panel;
        }
        let mut controls = div().h_flex().gap_2().child(self.submit_button(
            card,
            if running {
                "Send"
            } else if planning {
                "Start planning"
            } else {
                "Start substep"
            },
            false,
            cx,
        ));
        if running {
            if live.is_some_and(|session| session.busy) {
                controls = controls.child(self.command_button(
                    card,
                    "Interrupt",
                    || AgentCommand::Interrupt,
                    cx,
                ));
            }
            controls = controls.child(self.command_button(card, "Stop", || AgentCommand::Stop, cx));
        }
        let mut composer = div()
            .v_flex()
            .gap_2()
            .flex_shrink_0()
            .child(Input::new(&self.composer));
        if !self.attachments.is_empty() {
            composer = composer.child(self.attachment_list(cx));
        }
        panel.child(composer).child(
            div()
                .h_flex()
                .gap_2()
                .flex_shrink_0()
                .child(self.attach_button(cx))
                .child(controls),
        )
    }

    /// Keep the chat at its newest message while the researcher hasn't scrolled up, and
    /// jump there when a message arrives or another card is selected.
    fn follow_chat(&mut self) {
        let card = self.workspace.selection.card.clone();
        let length = card
            .as_ref()
            .and_then(|card| self.workspace.agents.live.get(card))
            .map_or(0, |live| live.chat.len() + live.pending.len());
        let at_bottom = -self.chat_scroll.offset().y >= self.chat_scroll.max_offset().y - px(4.);
        if at_bottom || self.chat_seen != (card.clone(), length) {
            if self.chat_seen.0 != card {
                self.attachments.clear();
            }
            self.chat_seen = (card, length);
            self.chat_scroll.scroll_to_bottom();
        }
    }

    fn submit_button(
        &self,
        card: &str,
        label: &'static str,
        answering: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let card = card.to_owned();
        Button::new(label)
            .primary()
            .label(label)
            .on_click(cx.listener(move |studio, _, window, cx| {
                studio.submit(&card, answering, window, cx);
            }))
    }

    /// Send the composer's text to the selected card's agent: an answer to its
    /// pending question, a message, or the first instruction when starting it.
    pub fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.workspace.selection.card.clone() else {
            return;
        };
        let Some(live) = self.workspace.agents.live.get(&card) else {
            return self.submit(&card, false, window, cx);
        };
        match live.pending.front() {
            Some(request) if request.tool_name == ASK_TOOL => self.submit(&card, true, window, cx),
            Some(_) => {}
            None => self.submit(&card, false, window, cx),
        }
    }

    fn submit(&mut self, card: &str, answering: bool, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.composer.read(cx).value();
        let prompt = prompt_with_attachments(&draft, &self.attachments);
        let running = self
            .workspace
            .agents
            .live
            .get(card)
            .is_some_and(LiveSession::running);
        let command = match (answering, running, prompt.is_empty()) {
            (true, _, true) | (false, true, true) => return,
            (true, _, false) => AgentCommand::Resolve {
                allow: true,
                answer: Some(prompt.clone()),
            },
            (false, true, false) => AgentCommand::Send(prompt.clone()),
            (false, false, false) => AgentCommand::StartWith(prompt),
            (false, false, true) => AgentCommand::Start,
        };
        self.workspace.command(card, command);
        self.attachments.clear();
        self.composer
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn attach_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("attach-files")
            .label("Attach files")
            .on_click(cx.listener(|studio, _, _, cx| {
                match projects::pick_files("Attach files to the message") {
                    Ok(Some(paths)) => {
                        for path in paths {
                            if !studio.attachments.contains(&path) {
                                studio.attachments.push(path);
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(err) => studio.workspace.error = Some(err),
                }
                cx.notify();
            }))
    }

    fn attachment_list(&self, cx: &mut Context<Self>) -> Div {
        let mut list = div().h_flex().flex_wrap().gap_1();
        for (index, path) in self.attachments.iter().enumerate() {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into(),
            );
            let kind = if is_image(path) { "Image" } else { "File" };
            list = list.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .bg(cx.theme().muted)
                    .child(format!("{kind}: {name}"))
                    .child(
                        Button::new(SharedString::from(format!("remove-attachment-{index}")))
                            .label("Remove")
                            .on_click(cx.listener(move |studio, _, _, cx| {
                                if index < studio.attachments.len() {
                                    studio.attachments.remove(index);
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        list
    }

    fn command_button(
        &self,
        card: &str,
        label: &'static str,
        command: impl Fn() -> AgentCommand + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        let card = card.to_owned();
        Button::new(label)
            .label(label)
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.workspace.command(&card, command());
                cx.notify();
            }))
    }

    fn request_form(&self, card: &str, request: &PermissionRequest, cx: &mut Context<Self>) -> Div {
        let deny = || AgentCommand::Resolve {
            allow: false,
            answer: None,
        };
        let form = div().v_flex().gap_2();
        if request.tool_name == ASK_TOOL {
            let question = request.input["question"]
                .as_str()
                .unwrap_or("Your answer is needed");
            let mut form = form.child(question.to_owned());
            for option in request.input["options"].as_array().into_iter().flatten() {
                if let Some(label) = option["label"].as_str() {
                    let answer = label.to_owned();
                    let card = card.to_owned();
                    form = form.child(
                        Button::new(SharedString::from(answer.clone()))
                            .label(answer.clone())
                            .on_click(cx.listener(move |studio, _, _, cx| {
                                studio.workspace.command(
                                    &card,
                                    AgentCommand::Resolve {
                                        allow: true,
                                        answer: Some(answer.clone()),
                                    },
                                );
                                cx.notify();
                            })),
                    );
                    if let Some(description) = option["description"].as_str() {
                        form = form.child(div().text_sm().child(description.to_owned()));
                    }
                }
            }
            let mut answer = form.child(Input::new(&self.composer));
            if !self.attachments.is_empty() {
                answer = answer.child(self.attachment_list(cx));
            }
            return answer.child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(self.attach_button(cx))
                    .child(self.submit_button(card, "Answer", true, cx))
                    .child(self.command_button(card, "Skip", deny, cx)),
            );
        }
        form.child(format!("Allow {}?", request.display_name))
            .child(
                div()
                    .id("permission-input")
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .text_sm()
                    .child(request.input.to_string()),
            )
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(self.command_button(
                        card,
                        "Allow",
                        || AgentCommand::Resolve {
                            allow: true,
                            answer: None,
                        },
                        cx,
                    ))
                    .child(self.command_button(card, "Deny", deny, cx)),
            )
    }
}

pub(super) fn is_image(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "avif" | "bmp" | "gif" | "jpeg" | "jpg" | "png" | "svg" | "tif" | "tiff" | "webp"
            )
        })
}

fn chat_message(item: &ChatItem, cx: &App) -> Div {
    let (label, body) = match item {
        ChatItem::User(text) => ("You", text.clone()),
        ChatItem::Agent(text) => ("Agent", text.clone()),
        ChatItem::Question { text, answer } => ("Question", format!("{text}\n{answer}")),
        ChatItem::Notice { text, error } => {
            (if *error { "Error" } else { "Session" }, text.clone())
        }
        ChatItem::Tool {
            name,
            summary,
            nested,
            result,
            ..
        } => {
            let mut detail = format!("{name} · {summary}");
            if let Some((output, failed)) = result {
                detail.push_str(if *failed { "\nError · " } else { "\n" });
                detail.push_str(output);
            }
            (if *nested { "Subagent tool" } else { "Tool" }, detail)
        }
    };
    div()
        .v_flex()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(div().text_sm().child(body))
}
