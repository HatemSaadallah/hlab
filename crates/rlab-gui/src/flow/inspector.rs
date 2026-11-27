//! The inspector: the selected card's metadata and gates, and the selected step's
//! contract (what it must produce, which tools, which questions) with its trace.

use std::path::Path;

use egui::{RichText, Ui};
use rlab_core::project::card::Card;
use rlab_core::project::playbook::Step;
use rlab_core::project::trace::TraceKind;

use crate::state::CardView;
use crate::ui::theme;
use rlab_core::types::GateState;

pub fn show(ui: &mut Ui, root: &Path, card: &Card, view: &CardView, step_id: Option<&str>) {
    egui::ScrollArea::vertical()
        .id_salt("inspector")
        .show(ui, |ui| {
            card_section(ui, card);
            ui.separator();
            let index = step_id
                .and_then(|id| view.playbook.step_index(id))
                .or_else(|| view.playbook.step_index(&card.meta.step));
            match index {
                Some(index) => step_section(ui, root, card, view, index),
                None => {
                    ui.weak("Select a step on the flow.");
                }
            }
        });
}

fn card_section(ui: &mut Ui, card: &Card) {
    let meta = &card.meta;
    ui.label(RichText::new(&meta.title).heading());
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&meta.id).monospace().color(theme::TEXT_DIM));
        ui.label(
            RichText::new(meta.status.name())
                .color(theme::status_color(meta.status))
                .strong(),
        );
        ui.label(RichText::new(format!("playbook: {}", meta.playbook)).color(theme::TEXT_DIM));
    });
    if let Some(baseline) = &meta.baseline {
        ui.label(format!("Baseline: {baseline}"));
    }
    if !meta.gates.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (gate, state) in &meta.gates {
                let (text, color) = match state {
                    GateState::Pending => (format!("{gate} pending"), theme::GREY),
                    GateState::Pass => (format!("{gate} ✔"), theme::GREEN),
                    GateState::Fail(n) => (format!("{gate} ✖ #{n}"), theme::RED),
                };
                ui.label(RichText::new(text).color(color).monospace());
            }
        });
    }
    if !card.body.trim().is_empty() {
        ui.label(RichText::new(card.body.trim()).italics());
    }
}

fn step_section(ui: &mut Ui, root: &Path, card: &Card, view: &CardView, index: usize) {
    let step = &view.playbook.steps[index];
    let node = &view.nodes[index];
    ui.label(
        RichText::new(format!("{}  {}", theme::step_icon(step.kind), step.title))
            .size(17.0)
            .strong(),
    );
    ui.label(
        RichText::new(format!(
            "{} · {}",
            theme::step_kind_name(step.kind),
            theme::node_state_name(node.state)
        ))
        .color(theme::node_color(node.state)),
    );
    if !step.summary.is_empty() {
        ui.label(&step.summary);
    }
    ui.add_space(6.0);
    contract(ui, root, card, step);
    ui.add_space(6.0);
    ui.label(RichText::new(format!("Trace ({} events)", node.events.len())).strong());
    for &event_index in &node.events {
        let event = &view.trace[event_index];
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("⏺").color(theme::event_color(&event.kind)));
            ui.label(
                RichText::new(theme::clock(event.ts_ms))
                    .small()
                    .color(theme::TEXT_DIM),
            );
            ui.label(event.label());
        });
        if let TraceKind::Gate { reasons, .. } = &event.kind {
            for reason in reasons {
                ui.label(
                    RichText::new(format!("    ↳ {reason}"))
                        .color(theme::RED)
                        .small(),
                );
            }
        }
    }
}

/// The step's contract: files it must produce (ticked when present), tools, questions.
fn contract(ui: &mut Ui, root: &Path, card: &Card, step: &Step) {
    if !step.produces.is_empty() {
        ui.label(RichText::new("Must produce").strong());
        for template in &step.produces {
            let relative = template.replace("{id}", &card.meta.id);
            let exists = root.join(&relative).exists();
            let (mark, color) = if exists {
                ("✔", theme::GREEN)
            } else {
                ("○", theme::GREY)
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(mark).color(color));
                ui.label(RichText::new(relative).monospace().small());
            });
        }
    }
    list(ui, "Tools", &step.tools, true);
    list(ui, "Asks you", &step.ask, false);
    if let Some(gate) = &step.gate {
        ui.label(format!("Closed by gate {gate}"));
    }
    if let Some(subagent) = &step.subagent {
        ui.label(format!("Subagent: {subagent}"));
    }
}

fn list(ui: &mut Ui, title: &str, items: &[String], monospace: bool) {
    if items.is_empty() {
        return;
    }
    ui.label(RichText::new(title).strong());
    for item in items {
        let text = RichText::new(format!("• {item}"));
        ui.label(if monospace {
            text.monospace().small()
        } else {
            text
        });
    }
}
