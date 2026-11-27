//! The conversation with a card's agent: the researcher's messages as bubbles, the
//! agent's replies as formatted Markdown, and tool calls as one quiet line each.

use gpui_kit::component::text::TextView;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::live::{ASK_TOOL, ChatItem};
use rlab_app::agents::state::describe_tool;

/// One chat entry, or `None` for entries another entry already shows (the `ask_user`
/// tool call is shown as its question).
pub fn chat_item(card: &str, index: usize, item: &ChatItem, cx: &App) -> Option<AnyElement> {
    let theme = cx.theme();
    let element = match item {
        ChatItem::User(text) => div()
            .w_full()
            .h_flex()
            .justify_end()
            .child(
                div()
                    .max_w(relative(0.88))
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(theme.primary.opacity(0.14))
                    .text_sm()
                    .child(markdown(card, index, text)),
            )
            .into_any_element(),
        ChatItem::Agent(text) => div()
            .w_full()
            .text_sm()
            .child(markdown(card, index, text))
            .into_any_element(),
        ChatItem::Question { text, answer } => question(text, answer, cx).into_any_element(),
        ChatItem::Notice { text, error } => div()
            .w_full()
            .text_xs()
            .text_color(if *error {
                theme.danger
            } else {
                theme.muted_foreground
            })
            .child(text.clone())
            .into_any_element(),
        ChatItem::Tool { name, .. } if name == ASK_TOOL => return None,
        ChatItem::Tool {
            name,
            summary,
            result,
            nested,
            ..
        } => tool_line(name, summary, result.as_ref(), *nested, cx).into_any_element(),
    };
    Some(element)
}

fn markdown(card: &str, index: usize, text: &str) -> TextView {
    TextView::markdown(
        SharedString::from(format!("chat-{card}-{index}")),
        text.to_string(),
    )
    .selectable(true)
}

fn question(text: &str, answer: &str, cx: &App) -> Div {
    let theme = cx.theme();
    let mut card = div()
        .v_flex()
        .gap_1()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(theme.warning.opacity(0.4))
        .bg(theme.warning.opacity(0.06))
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("Question"),
        )
        .child(div().text_sm().child(text.to_string()));
    if !answer.is_empty() {
        card = card.child(
            div()
                .text_sm()
                .font_semibold()
                .child(format!("You answered: {answer}")),
        );
    }
    card
}

fn tool_line(
    name: &str,
    summary: &str,
    result: Option<&(String, bool)>,
    nested: bool,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let (mark, color) = match result {
        None => ("…", theme.muted_foreground),
        Some((_, true)) => ("✗", theme.danger),
        Some((_, false)) => ("✓", theme.success),
    };
    let mut line = div()
        .h_flex()
        .gap_2()
        .items_center()
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(div().w(px(12.)).text_color(color).child(mark))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(describe_tool(name, summary)),
        );
    if nested {
        line = line.child(div().child("subagent"));
    }
    line
}
