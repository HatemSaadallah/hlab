//! Conversation and researcher decisions for the selected card.

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::AgentCommand;
use rlab_app::agents::live::{ASK_TOOL, ChatItem, LiveSession};
use rlab_core::agent::PermissionRequest;

use crate::Studio;

impl Studio {
    pub fn agent_panel(&self, cx: &mut Context<Self>) -> Div {
        let panel = div()
            .v_flex()
            .w(px(340.))
            .flex_shrink_0()
            .h_full()
            .p(self.appearance.padding())
            .gap_3()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(div().text_lg().child("Card agent"));
        let Some(card) = self.workspace.selection.card.as_deref() else {
            return panel.child("Select a card to open its conversation.");
        };
        let live = self.workspace.agents.live.get(card);
        let queued = self.workspace.agents.is_queued(card);
        let running = live.is_some_and(LiveSession::running);
        let mut conversation = div()
            .id("chat-history")
            .v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .overflow_y_scroll();
        if let Some(live) = live {
            for item in &live.chat {
                conversation = conversation.child(chat_message(item, cx));
            }
        }
        let status = match live {
            _ if queued => "Waiting for a session slot",
            Some(live) if !live.pending.is_empty() => "Waiting for your response",
            Some(live) if live.limit_hit => "Usage limit reached",
            Some(live) if live.busy => "Working",
            _ if running => "Ready",
            Some(_) => "Stopped",
            None => "Ready to start",
        };
        let panel = panel
            .child(div().text_sm().child(status))
            .child(conversation);
        if let Some(request) = live.and_then(|session| session.pending.front()) {
            return panel.child(self.request_form(card, request, cx));
        }
        if queued {
            return panel;
        }
        let mut controls = div().h_flex().gap_2().child(self.submit_button(
            card,
            if running { "Send" } else { "Start agent" },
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
        panel.child(Input::new(&self.composer)).child(controls)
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
                let draft = studio.composer.read(cx).value();
                let prompt = draft.trim();
                let running = studio
                    .workspace
                    .agents
                    .live
                    .get(&card)
                    .is_some_and(LiveSession::running);
                let command = match (answering, running, prompt.is_empty()) {
                    (true, _, true) | (false, true, true) => return,
                    (true, _, false) => AgentCommand::Resolve {
                        allow: true,
                        answer: Some(prompt.to_owned()),
                    },
                    (false, true, false) => AgentCommand::Send(prompt.to_owned()),
                    (false, false, false) => AgentCommand::StartWith(prompt.to_owned()),
                    (false, false, true) => AgentCommand::Start,
                };
                studio.workspace.command(&card, command);
                studio
                    .composer
                    .update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            }))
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
            return form.child(Input::new(&self.composer)).child(
                div()
                    .h_flex()
                    .gap_2()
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
