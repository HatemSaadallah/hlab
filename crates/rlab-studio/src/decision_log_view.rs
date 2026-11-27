//! The Decision log tab: everything that shaped the project, newest first, with who
//! decided, about which substep, and why.

use std::time::{Duration, Instant};

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::decision_log::{self, LogEntry, LogFilter};

use crate::Studio;

/// Read the log at most this often while the tab is open.
const REFRESH: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct DecisionLogView {
    entries: Vec<LogEntry>,
    filter: LogFilter,
    read_at: Option<Instant>,
    error: Option<String>,
}

impl DecisionLogView {
    /// Read the log again on the next draw.
    pub fn invalidate(&mut self) {
        self.read_at = None;
    }
}

/// The colour and label of an author badge.
fn author_style(author: &str, cx: &App) -> (Hsla, &'static str) {
    let theme = cx.theme();
    match author {
        "researcher" => (theme.primary, "you"),
        "lead" => (theme.info, "lead"),
        "agent" => (theme.warning, "agent"),
        _ => (theme.muted_foreground, "rlab"),
    }
}

impl Studio {
    pub fn decision_log_tab(&mut self, cx: &mut Context<Self>) -> Div {
        let stale = self
            .log_view
            .read_at
            .is_none_or(|at| at.elapsed() > REFRESH);
        if stale {
            match decision_log::read(&self.workspace.root) {
                Ok(entries) => {
                    self.log_view.entries = entries;
                    self.log_view.error = None;
                }
                Err(err) => self.log_view.error = Some(err.to_string()),
            }
            self.log_view.read_at = Some(Instant::now());
        }
        let muted = cx.theme().muted_foreground;
        let mut filters = div().h_flex().gap_1();
        for filter in LogFilter::ALL {
            let button = Button::new(SharedString::from(format!("log-{}", filter.label())))
                .label(filter.label());
            let button = if filter == self.log_view.filter {
                button.primary()
            } else {
                button
            };
            filters = filters.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.log_view.filter = filter;
                cx.notify();
            })));
        }
        let open = Button::new("log-open")
            .ghost()
            .label("Open file")
            .on_click(cx.listener(|studio, _, _, cx| {
                let path = rlab_core::project::decisions::path(&studio.workspace.root);
                if path.exists() {
                    cx.open_with_system(&path);
                }
            }));
        let header = div()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .child(div().text_lg().child("Decision log"))
                            .child(div().text_xs().text_color(muted).child(
                                "research/decision-log.md · committed with the project · newest first",
                            )),
                    )
                    .child(open),
            )
            .child(filters.flex_wrap());
        let mut tab = div().v_flex().gap_3().child(header);
        if let Some(error) = &self.log_view.error {
            tab = tab.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(error.clone()),
            );
        }
        tab.child(self.log_entries(cx))
    }

    fn log_entries(&self, cx: &App) -> Div {
        let theme = cx.theme();
        let filter = self.log_view.filter;
        let shown: Vec<&LogEntry> = self
            .log_view
            .entries
            .iter()
            .filter(|entry| filter.keeps(entry))
            .collect();
        if shown.is_empty() {
            return div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("Nothing recorded yet. Plans, approvals, checks and decisions appear here as the work happens.");
        }
        let mut list = div()
            .v_flex()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .overflow_hidden();
        let mut day = "";
        for entry in shown {
            if entry.day != day {
                day = &entry.day;
                list = list.child(
                    div()
                        .px_4()
                        .py_2()
                        .bg(theme.muted)
                        .text_sm()
                        .child(entry.day.clone()),
                );
            }
            list = list.child(self.log_row(entry, cx));
        }
        list
    }

    fn log_row(&self, entry: &LogEntry, cx: &App) -> Div {
        let theme = cx.theme();
        let (color, label) = author_style(&entry.author, cx);
        let mut text = div().v_flex().flex_1().min_w_0().gap_1();
        if let Some(task) = &entry.task {
            let title = self
                .workspace
                .project
                .as_ref()
                .and_then(|project| project.card(task))
                .map_or(task.clone(), |card| card.meta.title.clone());
            text = text.child(div().text_xs().text_color(theme.primary).child(title));
        }
        text = text.child(div().text_sm().child(entry.what.clone()));
        if let Some(why) = &entry.why {
            text = text.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("Because {why}")),
            );
        }
        div()
            .h_flex()
            .gap_3()
            .items_start()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .w(px(42.))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(entry.time.clone()),
            )
            .child(
                div()
                    .px_2()
                    .rounded_full()
                    .border_1()
                    .border_color(color)
                    .text_xs()
                    .text_color(color)
                    .child(label),
            )
            .child(text)
    }
}
