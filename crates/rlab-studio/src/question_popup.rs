//! Questions from agents pop up over the studio, whichever card is selected: the
//! question, its options and a free answer. A desktop notification announces each new
//! question in case rlab is not in front.

use std::collections::HashSet;

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::AgentCommand;
use rlab_app::agents::live::ASK_TOOL;
use serde_json::Value;

use crate::Studio;

pub struct QuestionPopup {
    answer: Entity<InputState>,
    /// The option picked for the question on screen.
    selected: Option<String>,
    /// Questions put off with "Later"; they stay answerable in their card's chat.
    later: HashSet<String>,
    /// Questions a desktop notification was already sent for.
    announced: HashSet<String>,
}

impl QuestionPopup {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        QuestionPopup {
            answer: cx
                .new(|cx| InputState::new(window, cx).placeholder("Or write your own answer…")),
            selected: None,
            later: HashSet::new(),
            announced: HashSet::new(),
        }
    }
}

/// A waiting question: which card asks, and the request.
struct Waiting {
    card: String,
    request_id: String,
    input: Value,
}

impl Studio {
    fn waiting_questions(&self) -> Vec<Waiting> {
        let mut cards: Vec<&String> = self.workspace.agents.live.keys().collect();
        cards.sort();
        cards
            .into_iter()
            .filter_map(|card| {
                let request = self.workspace.agents.live[card].pending.front()?;
                (request.tool_name == ASK_TOOL).then(|| Waiting {
                    card: card.clone(),
                    request_id: request.request_id.clone(),
                    input: request.input.clone(),
                })
            })
            .collect()
    }

    /// The pop-up for the first question not put off, or nothing.
    pub fn question_popup(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let waiting = self.waiting_questions();
        for question in &waiting {
            if self.question.announced.insert(question.request_id.clone()) {
                announce(&self.agent_title(&question.card), &question.input);
            }
        }
        let count = waiting.len();
        let question = waiting
            .into_iter()
            .find(|q| !self.question.later.contains(&q.request_id))?;
        let theme = cx.theme().clone();
        let title = self.agent_title(&question.card);
        let text = question.input["question"]
            .as_str()
            .unwrap_or("Your answer is needed")
            .to_string();
        let mut dialog = div()
            .v_flex()
            .gap_3()
            .w(px(600.))
            .p_6()
            .rounded_xl()
            .border_1()
            .border_color(theme.warning)
            .bg(theme.secondary)
            .shadow_lg()
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .px_2()
                            .rounded_full()
                            .border_1()
                            .border_color(theme.warning)
                            .text_xs()
                            .text_color(theme.warning)
                            .child("Question"),
                    )
                    .child(div().text_xs().text_color(theme.muted_foreground).child(
                        if count > 1 {
                            format!("from {title} · {count} waiting")
                        } else {
                            format!("from {title}")
                        },
                    )),
            )
            .child(div().text_lg().font_semibold().child(text));
        if let Some(header) = question.input["header"].as_str().filter(|h| !h.is_empty()) {
            dialog = dialog.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(header.to_string()),
            );
        }
        for option in question.input["options"].as_array().into_iter().flatten() {
            if let Some(label) = option["label"].as_str() {
                dialog = dialog.child(self.question_option(
                    &question.card,
                    label,
                    option["description"].as_str(),
                    cx,
                ));
            }
        }
        let card = question.card.clone();
        let request_id = question.request_id.clone();
        dialog = dialog.child(Input::new(&self.question.answer)).child(
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(
                            "The agent waits until you answer. Later keeps it waiting in its chat.",
                        ),
                )
                .child(
                    Button::new("question-later")
                        .ghost()
                        .label("Later")
                        .on_click(cx.listener(move |studio, _, _, cx| {
                            studio.question.later.insert(request_id.clone());
                            studio.question.selected = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("question-answer")
                        .primary()
                        .label("Answer")
                        .on_click(cx.listener(move |studio, _, window, cx| {
                            studio.answer_question(&card, window, cx);
                        })),
                ),
        );
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::black().opacity(0.55))
                .child(dialog),
        )
    }

    /// One option: a click highlights it, a double-click answers with it at once.
    fn question_option(
        &self,
        card: &str,
        label: &str,
        description: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let selected = self.question.selected.as_deref() == Some(label);
        let recommended = label.contains("(Recommended)");
        let shown = label.replace("(Recommended)", "").trim().to_string();
        let mut title = div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(div().font_semibold().child(shown));
        if recommended {
            title = title.child(
                div()
                    .px_2()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.primary)
                    .text_xs()
                    .text_color(theme.primary)
                    .child("Recommended"),
            );
        }
        let mut option = div().v_flex().gap_1().child(title);
        if let Some(description) = description {
            option = option.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(description.to_string()),
            );
        }
        let value = label.to_string();
        let card = card.to_string();
        div()
            .id(SharedString::from(format!("question-option-{label}")))
            .px_4()
            .py_3()
            .rounded_lg()
            .cursor_pointer()
            .border_1()
            .border_color(if selected {
                theme.primary
            } else {
                theme.border
            })
            .bg(theme.muted)
            .hover(|style| style.border_color(theme.primary))
            .child(option)
            .on_click(cx.listener(move |studio, event: &ClickEvent, window, cx| {
                if event.click_count() >= 2 {
                    studio.send_answer(&card, value.clone(), window, cx);
                    return;
                }
                studio.question.selected = Some(value.clone());
                cx.notify();
            }))
    }

    fn answer_question(&mut self, card: &str, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.question.answer.read(cx).value().trim().to_string();
        let answer = if typed.is_empty() {
            self.question.selected.clone()
        } else {
            Some(typed)
        };
        let Some(answer) = answer else {
            self.workspace.error = Some("Pick an option or write an answer first.".to_string());
            cx.notify();
            return;
        };
        self.send_answer(card, answer, window, cx);
    }

    fn send_answer(
        &mut self,
        card: &str,
        answer: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace.command(
            card,
            AgentCommand::Resolve {
                allow: true,
                answer: Some(answer),
            },
        );
        self.question.selected = None;
        self.question
            .answer
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }
}

/// Tell the desktop an agent is asking something (Linux notification service).
#[cfg(target_os = "linux")]
fn announce(asker: &str, input: &Value) {
    let question = input["question"]
        .as_str()
        .unwrap_or("An agent needs your answer");
    let result = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.Notifications",
            "--object-path",
            "/org/freedesktop/Notifications",
            "--method",
            "org.freedesktop.Notifications.Notify",
            "rlab",
            "0",
            "rlab",
            &format!("{asker} asks"),
            question,
            "[]",
            "{}",
            "10000",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    // The pop-up in the window is the main signal; a missing notification service only
    // loses the extra alert, so it is reported on stderr and not shown as an error.
    if let Err(err) = result {
        eprintln!("rlab: desktop notification failed: {err}");
    }
}

#[cfg(not(target_os = "linux"))]
fn announce(_asker: &str, _input: &Value) {}
