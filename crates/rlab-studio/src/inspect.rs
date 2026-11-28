//! Selected card playbook, run measurements, checker findings and recorded events.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use gpui_kit::{
    component::{button::*, *},
    *,
};
use rlab_core::{
    checker,
    project::trace::TraceKind,
    runs::{metrics, record},
    types::{RunState, Status},
};

use crate::Studio;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Playbook,
    Timeline,
    Runs,
    Review,
    Git,
    Compute,
    DecisionLog,
}

#[derive(Default)]
pub struct Inspector {
    tab: Tab,
    runs: Option<RunSnapshot>,
}

impl Inspector {
    /// Switch to the Decision log tab (Workflow > Open Decision Log).
    pub fn show_decision_log(&mut self) {
        self.tab = Tab::DecisionLog;
    }
}

struct RunSnapshot {
    root: PathBuf,
    card: String,
    requested: Instant,
    rows: Vec<String>,
    loading: bool,
}

fn run_rows(root: &Path, card: &str) -> rlab_core::Result<Vec<String>> {
    let mut rows = Vec::new();
    for run in record::list(root, card)?.into_iter().rev() {
        let state = match run.local_state(root) {
            RunState::Running => "Running".to_owned(),
            RunState::Finished(0) => "Succeeded".to_owned(),
            RunState::Finished(code) => format!("Failed (exit {code})"),
        };
        rows.push(format!(
            "{} · {:?} · {} · {state}",
            run.run, run.kind, run.target
        ));
        let path = run.dir(root).join("metrics.jsonl");
        if path.exists() {
            match metrics::read(&path) {
                Ok(samples) => {
                    for (name, (last, min, max, count)) in metrics::summary(&samples) {
                        rows.push(format!(
                            "{name}  {last}   ·   min {min}   ·   max {max}   ·   {count} samples"
                        ));
                    }
                }
                Err(err) => rows.push(err.to_string()),
            }
        }
    }
    if rows.is_empty() {
        rows.push("No runs recorded for this card.".into());
    }
    Ok(rows)
}

impl Studio {
    fn refresh_runs(&mut self, card: &str, cx: &mut Context<Self>) {
        let root = self.workspace.root.clone();
        let previous = self
            .inspector
            .runs
            .take()
            .filter(|cache| cache.root == root && cache.card == card);
        if previous
            .as_ref()
            .is_some_and(|s| s.loading || s.requested.elapsed() < Duration::from_secs(4))
        {
            self.inspector.runs = previous;
            return;
        }
        let requested = Instant::now();
        let card = card.to_owned();
        self.inspector.runs = Some(RunSnapshot {
            root: root.clone(),
            card: card.clone(),
            requested,
            loading: true,
            rows: previous.map_or_else(|| vec!["Reading run records…".into()], |s| s.rows),
        });
        let work = cx
            .background_executor()
            .spawn(async move { run_rows(&root, &card) });
        cx.spawn(async move |this, cx| {
            let rows = work.await.unwrap_or_else(|err| vec![err.to_string()]);
            let _ = this.update(cx, |studio, cx| {
                if let Some(snapshot) = studio
                    .inspector
                    .runs
                    .as_mut()
                    .filter(|s| s.requested == requested)
                {
                    snapshot.rows = rows;
                    snapshot.loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn inspector_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let mut tabs = div().h_flex().gap_1().px_3().py_2();
        for (tab, title) in [
            (Tab::Playbook, "Playbook"),
            (Tab::Timeline, "Timeline"),
            (Tab::Runs, "Runs"),
            (Tab::Review, "Review"),
            (Tab::Git, "Git"),
            (Tab::Compute, "Compute"),
            (Tab::DecisionLog, "Decision log"),
        ] {
            let button = Button::new(title).label(title);
            let button = if tab == self.inspector.tab {
                button.primary()
            } else {
                button
            };
            tabs = tabs.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.inspector.tab = tab;
                if tab == Tab::Git {
                    studio.refresh_git();
                }
                if tab == Tab::DecisionLog {
                    studio.log_view.invalidate();
                }
                cx.notify();
            })));
        }
        let panel = div().v_flex().h_full().flex_1().min_w_0().child(tabs);
        if self.inspector.tab == Tab::Playbook {
            return panel.child(self.playbook(cx));
        }
        let mut content = div()
            .id("inspector-detail")
            .overflow_y_scroll()
            .flex_1()
            .v_flex()
            .gap_2()
            .p(self.appearance.padding());
        if self.inspector.tab == Tab::Git {
            return panel.child(content.child(self.git_tab(cx)));
        }
        if self.inspector.tab == Tab::Compute {
            return panel.child(content.child(self.compute_tab(cx)));
        }
        if self.inspector.tab == Tab::DecisionLog {
            return panel.child(content.child(self.decision_log_tab(cx)));
        }
        let Some(card) = self.workspace.selection.card.clone() else {
            return panel.child(content.child("Select a research card."));
        };
        match self.inspector.tab {
            Tab::Timeline => content = content.child(self.timeline(cx)),
            Tab::Review => content = content.child(self.review(&card, cx)),
            Tab::Runs => {
                self.refresh_runs(&card, cx);
                if let Some(snapshot) = &self.inspector.runs {
                    content = content.children(snapshot.rows.clone());
                }
            }
            Tab::Playbook | Tab::Git | Tab::Compute | Tab::DecisionLog => unreachable!(),
        }
        panel.child(content)
    }

    fn timeline(&self, cx: &mut Context<Self>) -> Div {
        let mut list = div().v_flex().gap_2();
        let Some(view) = self.workspace.view.as_ref() else {
            return list;
        };
        if view.trace.is_empty() {
            return list.child("No events recorded for this card.");
        }
        for (index, event) in view.trace.iter().enumerate().rev() {
            let mut row = div()
                .id(("trace-event", index))
                .v_flex()
                .rounded_md()
                .p_2()
                .cursor_pointer()
                .child(div().text_xs().child(event.step.clone()))
                .child(event.label())
                .on_click(cx.listener(move |studio, _, _, cx| {
                    studio.workspace.select_event(index);
                    cx.notify();
                }));
            if self.workspace.selection.event == Some(index) {
                row = row.bg(cx.theme().accent);
                let detail = match &event.kind {
                    TraceKind::Gate { reasons, .. } => reasons.join("\n"),
                    TraceKind::Verdict { summary, .. } => summary.clone(),
                    TraceKind::FileProduced { sha256, .. } => format!("SHA-256 {sha256}"),
                    TraceKind::Question { answer, .. } => {
                        answer.clone().unwrap_or_else(|| "Awaiting answer".into())
                    }
                    TraceKind::Message { session, uuid, .. }
                    | TraceKind::ToolCall { session, uuid, .. } => {
                        format!("Session {session}\nMessage {uuid}")
                    }
                    _ => String::new(),
                };
                if !detail.is_empty() {
                    row = row.child(div().text_sm().child(detail));
                }
            }
            list = list.child(row);
        }
        list
    }

    fn review(&self, id: &str, cx: &mut Context<Self>) -> Div {
        let mut pane = div().v_flex().gap_2();
        let Some(card) = self.workspace.project.as_ref().and_then(|p| p.card(id)) else {
            return pane;
        };
        for (gate, state) in &card.meta.gates {
            pane = pane.child(format!("{gate} · {}", String::from(state.clone())));
        }
        if self.workspace.checks.is_running(id) {
            pane = pane.child("Review in progress…");
        } else if card.meta.status == Status::Check {
            let id = id.to_string();
            pane = pane.child(
                Button::new("run-check")
                    .label("Run checker")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.workspace.start_check(&id);
                        cx.notify();
                    })),
            );
        }
        if let Some(error) = self.workspace.checks.last_error.get(id) {
            pane = pane.child(error.clone());
        }
        match checker::latest_record(&self.workspace.root, id) {
            Ok(Some(record)) => {
                pane = pane.child(format!("Verdict #{} · {}", record.number, record.summary()));
                for result in record.results {
                    pane = pane.child(format!("{} · {}", result.checker, result.verdict.summary));
                    for finding in result.verdict.findings {
                        let location = finding.line.map_or(finding.file.clone(), |line| {
                            format!("{}:{line}", finding.file)
                        });
                        pane = pane.child(format!(
                            "{:?} · {location}\n{}",
                            finding.severity, finding.message
                        ));
                        if !finding.suggested_fix.is_empty() {
                            pane = pane.child(div().text_sm().child(finding.suggested_fix));
                        }
                    }
                }
                pane
            }
            Ok(None) => pane.child("No checker verdict recorded."),
            Err(err) => pane.child(err.to_string()),
        }
    }
}
