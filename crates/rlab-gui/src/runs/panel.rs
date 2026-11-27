//! The Runs tab: every run of the card, its curves next to the baseline's, and its log.

use std::collections::BTreeSet;
use std::path::Path;

use egui::{RichText, Ui};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use rlab_core::project::card::Card;
use rlab_core::runs::metrics::{self, Row};
use rlab_core::runs::{RunRecord, record};

use crate::ui::theme;
use rlab_core::types::RunState;

#[derive(Default)]
pub struct RunsView {
    pub selected_run: Option<String>,
    pub metric: Option<String>,
}

const LOG_LINES: usize = 40;

pub fn show(ui: &mut Ui, root: &Path, card: &Card, view: &mut RunsView) {
    let runs = match record::list(root, &card.meta.id) {
        Ok(runs) => runs,
        Err(err) => {
            ui.label(RichText::new(err.to_string()).color(theme::RED));
            return;
        }
    };
    if let Ok(usage) = rlab_core::runs::budget::usage(root, &card.meta.id) {
        let budget = usage
            .budget_hours
            .map_or("no budget".to_string(), |hours| format!("of {hours:.1}"));
        ui.label(
            RichText::new(format!(
                "{:.2} GPU-hours used, {budget}",
                usage.used_hours.max(0.0) + 0.0
            ))
            .small()
            .color(theme::TEXT_DIM),
        );
    }
    if runs.is_empty() {
        ui.weak("No runs yet. The agent starts them with `rlab run`.");
        return;
    }
    run_list(ui, root, &runs, view);
    let all_rows: Vec<(String, Vec<Row>)> = runs
        .iter()
        .filter_map(|run| {
            Some((
                run.run.clone(),
                metrics::read(&run.dir(root).join("metrics.jsonl")).ok()?,
            ))
        })
        .collect();
    let keys: BTreeSet<String> = all_rows
        .iter()
        .flat_map(|(_, rows)| rows.iter().flat_map(|row| row.values.keys().cloned()))
        .collect();
    if keys.is_empty() {
        ui.weak("No metrics logged yet.");
    } else {
        metric_plot(ui, root, card, &all_rows, &keys, view);
    }
    if let Some(run) = view
        .selected_run
        .as_ref()
        .and_then(|id| runs.iter().find(|run| &run.run == id))
    {
        log_tail(ui, root, run);
    }
}

fn run_list(ui: &mut Ui, root: &Path, runs: &[RunRecord], view: &mut RunsView) {
    for run in runs.iter().rev() {
        let (state, color) = match run.local_state(root) {
            RunState::Running => ("running".to_string(), theme::BLUE),
            RunState::Finished(0) => ("exit 0".to_string(), theme::GREEN),
            RunState::Finished(code) => (format!("exit {code}"), theme::RED),
        };
        let hours = record::hours_used(root, run);
        let label = format!(
            "{}  {:?}  {}  {state}  {:.2} h",
            run.run, run.kind, run.target, hours
        );
        let selected = view.selected_run.as_deref() == Some(run.run.as_str());
        if ui
            .selectable_label(
                selected,
                RichText::new(label).monospace().small().color(color),
            )
            .clicked()
        {
            view.selected_run = Some(run.run.clone());
        }
    }
}

fn metric_plot(
    ui: &mut Ui,
    root: &Path,
    card: &Card,
    all_rows: &[(String, Vec<Row>)],
    keys: &BTreeSet<String>,
    view: &mut RunsView,
) {
    let metric = view
        .metric
        .get_or_insert_with(|| keys.iter().next().cloned().unwrap_or_default())
        .clone();
    egui::ComboBox::from_id_salt("metric")
        .selected_text(format!("metric: {metric}"))
        .show_ui(ui, |ui| {
            for key in keys {
                ui.selectable_value(&mut view.metric, Some(key.clone()), key);
            }
        });
    let baseline = baseline_rows(root, card, &metric);
    Plot::new("run-curves")
        .height(220.0)
        .legend(Legend::default())
        .show(ui, |plot| {
            for (run, rows) in all_rows {
                let points: Vec<[f64; 2]> = rows
                    .iter()
                    .filter_map(|row| Some([row.step, *row.values.get(&metric)?]))
                    .collect();
                plot.line(Line::new(run.clone(), PlotPoints::from(points)));
            }
            if let Some((name, points)) = &baseline {
                plot.line(
                    Line::new(format!("baseline {name}"), PlotPoints::from(points.clone()))
                        .color(theme::GREY)
                        .style(egui_plot::LineStyle::dashed_loose()),
                );
            }
        });
}

/// The same metric from the baseline card's newest successful full run.
fn baseline_rows(root: &Path, card: &Card, metric: &str) -> Option<(String, Vec<[f64; 2]>)> {
    let baseline = card.meta.baseline.as_ref()?;
    let run = record::latest_success(root, baseline, rlab_core::types::RunKind::Full).ok()??;
    let rows = metrics::read(&run.dir(root).join("metrics.jsonl")).ok()?;
    let points = rows
        .iter()
        .filter_map(|row| Some([row.step, *row.values.get(metric)?]))
        .collect();
    Some((format!("{baseline}/{}", run.run), points))
}

fn log_tail(ui: &mut Ui, root: &Path, run: &RunRecord) {
    ui.label(RichText::new(format!("Log of {}", run.run)).strong());
    let text = std::fs::read_to_string(run.dir(root).join("log.txt")).unwrap_or_default();
    let tail: Vec<&str> = text.lines().rev().take(LOG_LINES).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    egui::ScrollArea::vertical()
        .id_salt("run-log")
        .max_height(200.0)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.label(RichText::new(tail.join("\n")).monospace().small());
        });
}
