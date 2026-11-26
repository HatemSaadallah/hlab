//! The studio window: board on the left, the selected card's flow in the centre,
//! the inspector on the right, and the trace timeline and log along the bottom.

use egui::{RichText, Ui};

use crate::monitor::Monitor;
use crate::state::{RightTab, Studio};
use crate::{
    agent_actions, agent_panel, board, checks, flow_canvas, inspector, runs_panel, theme, timeline,
    widgets,
};

pub struct StudioApp {
    studio: Studio,
}

impl StudioApp {
    pub fn new(studio: Studio) -> StudioApp {
        StudioApp { studio }
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let studio = &mut self.studio;
        let monitor = studio
            .monitor
            .get_or_insert_with(|| Monitor::start(studio.root.clone(), ctx.clone()));
        let finished_runs = monitor.drain();
        for (card, run, code) in &finished_runs {
            agent_actions::run_finished(studio, card, run, *code);
        }
        let agent_changed = agent_actions::pump_all(studio, &ctx);
        let files_changed =
            checks::update(studio, &ctx) || agent_changed || !finished_runs.is_empty();
        if files_changed || ui.input(|input| input.key_pressed(egui::Key::F5)) {
            studio.reload();
        }
        agent_actions::drain_queue(studio, &ctx);
        let sweeps: Vec<String> = studio
            .project
            .iter()
            .flat_map(|project| &project.cards)
            .filter(|card| card.meta.kind == rlab_core::card::Kind::Sweep)
            .map(|card| card.meta.id.clone())
            .collect();
        if let Some(created) = studio.new_card.show(&ctx, &studio.root.clone(), &sweeps) {
            studio.reload();
            studio.select_card(&created);
        }
        studio.settings.show(&ctx, &studio.root.clone());
        top_bar(ui, &mut self.studio);
        left_board(ui, &mut self.studio);
        right_panel(ui, &mut self.studio, &ctx);
        bottom_trace(ui, &mut self.studio);
        egui::CentralPanel::default().show(ui, |ui| centre_flow(ui, &mut self.studio));
    }
}

fn top_bar(ui: &mut Ui, studio: &mut Studio) {
    egui::Panel::top("top").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("rlab studio").strong().size(16.0));
            ui.separator();
            let folder = studio
                .root
                .canonicalize()
                .ok()
                .and_then(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| studio.root.display().to_string());
            ui.label(RichText::new(folder).monospace().color(theme::TEXT_DIM))
                .on_hover_text(studio.root.display().to_string());
            if ui
                .button("⟳ Reload")
                .on_hover_text("Re-read the project files (F5)")
                .clicked()
            {
                studio.reload();
            }
            if ui.button("⚙ Settings").clicked() {
                studio.settings.open = true;
            }
            ui.separator();
            widgets::gpu_strip(ui, studio);
            ui.separator();
            legend(ui);
            let checking = studio.checks.running_count();
            if checking > 0 {
                ui.separator();
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(RichText::new(format!("checker reviewing {checking}")).color(theme::TEAL));
            }
        });
        if let Some(error) = &studio.error {
            ui.label(RichText::new(error).color(theme::RED));
        }
    });
}

fn legend(ui: &mut Ui) {
    use rlab_core::flow::NodeState;
    for state in [
        NodeState::Done,
        NodeState::Active,
        NodeState::NeedsYou,
        NodeState::Failed,
        NodeState::Stale,
        NodeState::Pending,
    ] {
        ui.label(RichText::new("⏺").color(theme::node_color(state)));
        ui.label(RichText::new(theme::node_state_name(state)).small());
    }
}

fn left_board(ui: &mut Ui, studio: &mut Studio) {
    egui::Panel::left("board")
        .resizable(true)
        .default_size(270.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Board").strong());
                if ui.button("+ New card").clicked() {
                    studio.new_card.open = true;
                }
            });
            let Some(project) = &studio.project else {
                ui.weak("No project loaded.");
                return;
            };
            if project.cards.is_empty() {
                ui.weak("No cards in research/cards yet.");
                return;
            }
            let clicked = board::show(
                ui,
                project,
                &studio.progress,
                studio.selection.card.as_deref(),
            );
            if let Some(card_id) = clicked {
                studio.select_card(&card_id);
            }
        });
}

fn right_panel(ui: &mut Ui, studio: &mut Studio, ctx: &egui::Context) {
    egui::Panel::right("inspector")
        .resizable(true)
        .default_size(430.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let needs_you = studio
                    .live
                    .values()
                    .filter(|live| !live.pending.is_empty())
                    .count();
                let agent_label = if needs_you > 0 {
                    format!("Agent ({needs_you} waiting)")
                } else {
                    "Agent".to_string()
                };
                ui.selectable_value(&mut studio.right_tab, RightTab::Agent, agent_label);
                ui.selectable_value(&mut studio.right_tab, RightTab::Step, "Step");
                ui.selectable_value(&mut studio.right_tab, RightTab::Runs, "Runs");
            });
            ui.separator();
            let Some(card_id) = studio.view.as_ref().map(|view| view.card_id.clone()) else {
                ui.weak("Select a card.");
                return;
            };
            match studio.right_tab {
                RightTab::Agent => {
                    let Some(card) = studio
                        .project
                        .as_ref()
                        .and_then(|project| project.card(&card_id))
                        .cloned()
                    else {
                        return;
                    };
                    let queued = studio.start_queue.contains(&card_id);
                    let action = agent_panel::show(
                        ui,
                        studio.live.get_mut(&card_id),
                        &mut studio.agent,
                        &card,
                        queued,
                    );
                    if let Some(action) = action {
                        agent_actions::apply(studio, &card_id, action, ctx);
                    }
                }
                RightTab::Step => {
                    widgets::checker_section(ui, studio, &card_id, ctx);
                    step_inspector(ui, studio, &card_id);
                }
                RightTab::Runs => {
                    let card = studio
                        .project
                        .as_ref()
                        .and_then(|project| project.card(&card_id))
                        .cloned();
                    if let Some(card) = card {
                        egui::ScrollArea::vertical()
                            .id_salt("runs-tab")
                            .show(ui, |ui| {
                                runs_panel::show(ui, &studio.root, &card, &mut studio.runs_view);
                            });
                    }
                }
            }
        });
}

fn step_inspector(ui: &mut Ui, studio: &Studio, card_id: &str) {
    let (Some(project), Some(view)) = (&studio.project, &studio.view) else {
        return;
    };
    let Some(card) = project.card(card_id) else {
        return;
    };
    inspector::show(
        ui,
        &studio.root,
        card,
        view,
        studio.selection.step.as_deref(),
    );
}

fn bottom_trace(ui: &mut Ui, studio: &mut Studio) {
    egui::Panel::bottom("trace")
        .resizable(true)
        .default_size(250.0)
        .show(ui, |ui| {
            let Some(view) = &studio.view else {
                return;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("Trace").strong());
                ui.label(
                    RichText::new(format!("research/traces/{}.jsonl", view.card_id))
                        .monospace()
                        .small()
                        .color(theme::TEXT_DIM),
                );
            });
            let clicked = timeline::show(ui, &view.trace, &studio.selection);
            ui.separator();
            let logged = event_log(ui, studio);
            if let Some(index) = clicked.or(logged) {
                studio.select_event(index);
            }
        });
}

/// The trace as a list, filtered to the selected step when one is selected.
fn event_log(ui: &mut Ui, studio: &Studio) -> Option<usize> {
    let view = studio.view.as_ref()?;
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("event-log")
        .show(ui, |ui| {
            for (index, event) in view.trace.iter().enumerate() {
                if studio
                    .selection
                    .step
                    .as_deref()
                    .is_some_and(|step| step != event.step)
                {
                    continue;
                }
                let selected = studio.selection.event == Some(index);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("⏺").color(theme::event_color(&event.kind)));
                    ui.label(
                        RichText::new(theme::clock(event.ts_ms))
                            .monospace()
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                    ui.label(
                        RichText::new(format!("{:<12}", event.step))
                            .monospace()
                            .small(),
                    );
                    if ui.selectable_label(selected, event.label()).clicked() {
                        clicked = Some(index);
                    }
                });
            }
        });
    clicked
}

fn centre_flow(ui: &mut Ui, studio: &mut Studio) {
    let Some(view) = &studio.view else {
        ui.weak("Select a card on the board to see its flow.");
        return;
    };
    let waiting = studio
        .live
        .get(&view.card_id)
        .is_some_and(|live| !live.pending.is_empty());
    let nodes = nodes_with_waiting(&view.nodes, waiting);
    let selected = studio.selection.step.as_deref();
    let clicked = egui::ScrollArea::vertical()
        .id_salt("flow")
        .show(ui, |ui| {
            flow_canvas::show(ui, &view.playbook, &nodes, selected)
        })
        .inner;
    if let Some(step) = clicked {
        studio.right_tab = RightTab::Step;
        let same = studio.selection.step.as_deref() == Some(step.as_str());
        studio.selection.step = if same { None } else { Some(step) };
        studio.selection.event = None;
    }
}

/// While the agent waits on the researcher, its current step shows as needing them.
fn nodes_with_waiting(
    nodes: &[rlab_core::flow::FlowNode],
    waiting: bool,
) -> Vec<rlab_core::flow::FlowNode> {
    use rlab_core::flow::NodeState;
    let mut nodes = nodes.to_vec();
    if waiting
        && let Some(node) = nodes
            .iter_mut()
            .find(|node| node.state == NodeState::Active)
    {
        node.state = NodeState::NeedsYou;
    }
    nodes
}
