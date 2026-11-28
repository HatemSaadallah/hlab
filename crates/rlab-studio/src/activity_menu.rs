//! The top bar's live status ("2 agents working · 1 check running · 3 queued") as one
//! button. It opens a list of everything going on; clicking a row jumps to that
//! substep, or opens the project chat for the lead.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rlab_app::agents::LEAD_ID;
use rlab_app::agents::state::{AgentState, elapsed_label};

use crate::Studio;

/// One line of the menu: who, what it is doing, and how it is marked.
struct Row {
    agent: String,
    detail: String,
    marker: Marker,
}

#[derive(Clone, Copy)]
enum Marker {
    Working,
    NeedsYou,
    Checking,
    Queued,
}

impl Studio {
    /// Everything worth a row, most urgent first.
    fn activity_rows(&self) -> Vec<Row> {
        let agents = &self.workspace.agents;
        let mut ids: Vec<&String> = agents.live.keys().collect();
        ids.sort();
        let mut rows = Vec::new();
        for id in ids {
            let (detail, marker) = match agents.state(id) {
                AgentState::NeedsYou => ("Waiting for your answer".to_string(), Marker::NeedsYou),
                AgentState::LimitReached => {
                    ("Stopped by its usage limit".to_string(), Marker::NeedsYou)
                }
                AgentState::Working { activity, since } => (
                    format!("{activity} · {}", elapsed_label(since.elapsed())),
                    Marker::Working,
                ),
                _ => continue,
            };
            rows.push(Row {
                agent: id.clone(),
                detail,
                marker,
            });
        }
        rows.sort_by_key(|row| !matches!(row.marker, Marker::NeedsYou));
        for card in self.workspace.checks.running_cards() {
            let detail = "The independent checker is reviewing it".to_string();
            rows.push(Row {
                agent: card,
                detail,
                marker: Marker::Checking,
            });
        }
        for card in &agents.queue {
            let detail = "Waiting for a free session slot".to_string();
            rows.push(Row {
                agent: card.clone(),
                detail,
                marker: Marker::Queued,
            });
        }
        rows
    }

    /// The pills plus the check and queue counts, clickable as one.
    pub fn activity_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (muted, hover) = (theme.muted_foreground, theme.muted);
        let agents = &self.workspace.agents;
        let mut counts = Vec::new();
        let checks = self.workspace.checks.running_count();
        if checks > 0 {
            counts.push(plural(checks, "check running", "checks running"));
        }
        if !agents.queue.is_empty() {
            counts.push(format!("{} queued", agents.queue.len()));
        }
        let open = self.activity_menu_open;
        div()
            .id("activity-menu-button")
            .h_flex()
            .gap_2()
            .items_center()
            .px_1()
            .rounded_md()
            .cursor_pointer()
            .when(open, |el| el.bg(hover))
            .hover(move |style| style.bg(hover))
            .child(crate::activity::top_bar_status(agents, cx))
            .when(!counts.is_empty(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(counts.join("  ·  ")),
                )
            })
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.activity_menu_open = !studio.activity_menu_open;
                cx.notify();
            }))
    }

    pub fn activity_menu(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if !self.activity_menu_open {
            return None;
        }
        let rows = self.activity_rows();
        let theme = cx.theme().clone();
        let mut list = div()
            .v_flex()
            .gap_1()
            .w(px(440.))
            .p_2()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .shadow_lg();
        if rows.is_empty() {
            list = list.child(
                div()
                    .p_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Nothing is running."),
            );
        }
        for (index, row) in rows.into_iter().enumerate() {
            list = list.child(self.activity_row(index, row, cx));
        }
        Some(
            div()
                .id("activity-menu-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|studio, _, _, cx| {
                        studio.activity_menu_open = false;
                        cx.notify();
                    }),
                )
                .child(div().absolute().top(px(52.)).right(px(120.)).child(list)),
        )
    }

    fn activity_row(&self, index: usize, row: Row, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let marker = match row.marker {
            Marker::Working => Spinner::new()
                .color(theme.primary)
                .xsmall()
                .into_any_element(),
            Marker::Queued => Spinner::new()
                .color(theme.muted_foreground)
                .xsmall()
                .into_any_element(),
            Marker::NeedsYou => dot(theme.warning).into_any_element(),
            Marker::Checking => dot(theme.info).into_any_element(),
        };
        let agent = row.agent.clone();
        div()
            .id(SharedString::from(format!("activity-row-{index}")))
            .h_flex()
            .gap_2()
            .items_start()
            .p_2()
            .rounded_md()
            .cursor_pointer()
            .hover(|style| style.bg(theme.muted))
            .child(div().pt_1().child(marker))
            .child(
                div()
                    .v_flex()
                    .min_w_0()
                    .child(div().text_sm().child(self.agent_title(&row.agent)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(row.detail),
                    ),
            )
            // On mouse down, so the backdrop's mouse down does not close the menu first.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |studio, _, _, cx| {
                    cx.stop_propagation();
                    studio.jump_to_agent(&agent);
                    cx.notify();
                }),
            )
    }

    fn jump_to_agent(&mut self, agent: &str) {
        self.activity_menu_open = false;
        if agent == LEAD_ID {
            self.panels.chat = false;
            return;
        }
        self.workspace.select_card(agent);
    }
}

fn dot(color: Hsla) -> Div {
    div().size(px(8.)).rounded_full().bg(color)
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}
