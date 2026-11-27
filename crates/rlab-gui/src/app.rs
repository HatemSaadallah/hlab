//! The studio window: board on the left, the selected card's flow in the centre,
//! the inspector on the right, and the trace timeline and log along the bottom.

use egui::{RichText, Ui};

use crate::monitor::Monitor;
use crate::state::{RightTab, Studio};
use crate::{
    agent_actions, agent_panel, board, checks, flow_canvas, icons, inspector, kit, limit_modal,
    projects, runs_panel, theme, timeline, widgets,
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
            studio.select_card(&created.card_id);
            studio.right_tab = RightTab::Agent;
            if created.start_agent {
                if let Some(prompt) = created.prompt {
                    studio.first_prompts.insert(created.card_id.clone(), prompt);
                }
                agent_actions::request_start(studio, &created.card_id, &ctx);
            } else if let Some(prompt) = created.prompt {
                studio.agent.first_prompt = prompt;
            }
        }
        studio.settings.show(&ctx, &studio.root.clone());
        studio.git.show(&ctx, &studio.root.clone());
        studio.data.show(&ctx, &studio.root.clone());
        limit_modal::show(studio, &ctx);
        if let Some(request) = studio.new_project.show(&ctx) {
            studio.handle(request);
        }
        if !self.studio.has_project() {
            top_bar(ui, &mut self.studio);
            let centre = egui::Frame::new().fill(theme::BG_BASE);
            let request = egui::CentralPanel::default()
                .frame(centre)
                .show(ui, |ui| projects::welcome(ui, &mut self.studio.new_project))
                .inner;
            if let Some(request) = request {
                self.studio.handle(request);
            }
            return;
        }
        top_bar(ui, &mut self.studio);
        left_board(ui, &mut self.studio);
        right_panel(ui, &mut self.studio, &ctx);
        bottom_trace(ui, &mut self.studio);
        let centre = egui::Frame::new().fill(theme::BG_BASE);
        egui::CentralPanel::default()
            .frame(centre)
            .show(ui, |ui| centre_flow(ui, &mut self.studio));
    }
}

fn top_bar(ui: &mut Ui, studio: &mut Studio) {
    let frame = egui::Frame::new()
        .fill(theme::BG_PANEL)
        .inner_margin(egui::Margin::symmetric(14, 8))
        .stroke(egui::Stroke::new(1.0, theme::BORDER));
    egui::Panel::top("top").frame(frame).show(ui, |ui| {
        ui.horizontal(|ui| {
            brand(ui);
            ui.add_space(6.0);
            breadcrumb(ui, studio);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button(ui, icons::GEAR, "Settings").clicked() {
                    studio.settings.open = true;
                }
                if kit::icon_button(ui, icons::REFRESH, "Reload project files (F5)").clicked() {
                    studio.reload();
                }
                if kit::button(ui, icons::DATABASE, "Data & models").clicked() {
                    studio.data.open = true;
                }
                if let Some((branch, changes)) = studio.git_summary.clone() {
                    let label = if changes == 0 {
                        branch
                    } else {
                        format!("{branch} · {changes}")
                    };
                    let color = if changes == 0 {
                        theme::TEXT_SECONDARY
                    } else {
                        theme::WARNING
                    };
                    if kit::pill(ui, icons::GIT_BRANCH, &label, color)
                        .interact(egui::Sense::click())
                        .on_hover_text("Open Git: changes, diff, commit, push and pull")
                        .clicked()
                    {
                        studio.git.open = true;
                    }
                }
                ui.add_space(4.0);
                widgets::gpu_strip(ui, studio);
                let checking = studio.checks.running_count();
                if checking > 0 {
                    kit::pill(
                        ui,
                        icons::SEAL_CHECK,
                        &format!("Checker reviewing {checking}"),
                        theme::CYAN,
                    );
                }
                let limited = studio
                    .live
                    .values()
                    .any(|live| live.limit_hit && live.snooze_until.is_none());
                if limited
                    && kit::pill(ui, icons::WARNING, "Limit reached", theme::DANGER)
                        .interact(egui::Sense::click())
                        .on_hover_text("Choose: snooze, switch model, or use an API key")
                        .clicked()
                {
                    for live in studio.live.values_mut() {
                        live.limit_dismissed = false;
                    }
                }
                let waiting = studio
                    .live
                    .values()
                    .filter(|live| !live.pending.is_empty())
                    .count();
                if waiting > 0 {
                    kit::pill(
                        ui,
                        icons::WARNING,
                        &format!("{waiting} waiting for you"),
                        theme::WARNING,
                    );
                }
            });
        });
        if let Some(error) = &studio.error {
            ui.label(RichText::new(format!("{}  {error}", icons::WARNING)).color(theme::DANGER));
        }
    });
}

fn brand(ui: &mut Ui) {
    kit::icon_chip(ui, icons::SPARKLE, theme::ACCENT, 24.0);
    ui.label(
        RichText::new("rlab")
            .font(theme::semibold(15.0))
            .color(theme::TEXT_PRIMARY),
    );
}

fn breadcrumb(ui: &mut Ui, studio: &mut Studio) {
    let folder = studio
        .root
        .canonicalize()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| studio.root.display().to_string());
    ui.label(kit::muted("/"));
    let label = if studio.has_project() {
        folder
    } else {
        "Open a project".to_string()
    };
    if let Some(request) = projects::menu(ui, &label, &mut studio.new_project) {
        studio.handle(request);
    }
    let card = studio
        .view
        .as_ref()
        .and_then(|view| studio.project.as_ref()?.card(&view.card_id));
    if let Some(card) = card {
        ui.label(kit::muted("/"));
        ui.label(
            RichText::new(&card.meta.title)
                .font(theme::medium(13.0))
                .color(theme::TEXT_PRIMARY),
        );
    }
}

fn left_board(ui: &mut Ui, studio: &mut Studio) {
    egui::Panel::left("board")
        .resizable(true)
        .default_size(280.0)
        .frame(side_frame())
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{}  Board", icons::KANBAN)).font(theme::semibold(14.0)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::button(ui, icons::PLUS, "New").clicked() {
                        studio.new_card.open = true;
                    }
                });
            });
            ui.add_space(4.0);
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
        .default_size(440.0)
        .frame(side_frame())
        .show(ui, |ui| {
            let needs_you = studio
                .live
                .values()
                .filter(|live| !live.pending.is_empty())
                .count();
            let agent_label = if needs_you > 0 {
                format!("Agent · {needs_you}")
            } else {
                "Agent".to_string()
            };
            kit::tab_bar(
                ui,
                &mut studio.right_tab,
                &[
                    (RightTab::Agent, icons::ROBOT, agent_label.as_str()),
                    (RightTab::Step, icons::LIST_CHECKS, "Step"),
                    (RightTab::Runs, icons::CHART, "Runs"),
                ],
            );
            ui.add_space(8.0);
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
    let frame = egui::Frame::new()
        .fill(theme::BG_PANEL)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .stroke(egui::Stroke::new(1.0, theme::BORDER));
    egui::Panel::bottom("trace")
        .resizable(true)
        .default_size(240.0)
        .frame(frame)
        .show(ui, |ui| {
            let Some(view) = &studio.view else {
                return;
            };
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{}  Trace", icons::GRAPH)).font(theme::semibold(14.0)),
                );
                ui.label(kit::mono(format!("research/traces/{}.jsonl", view.card_id)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(step) = &studio.selection.step {
                        ui.label(kit::muted(format!("filtered to step {step}")).size(11.5));
                    }
                    ui.label(kit::muted(format!("{} events", view.trace.len())).size(11.5));
                });
            });
            ui.add_space(4.0);
            let clicked = timeline::show(ui, &view.trace, &studio.selection);
            ui.add_space(6.0);
            let logged = event_log(ui, studio);
            if let Some(index) = clicked.or(logged) {
                studio.select_event(index);
            }
        });
}

/// The trace as a list, filtered to the selected step when one is selected.
/// The trace as a list, filtered to the selected step when one is selected.
fn event_log(ui: &mut Ui, studio: &Studio) -> Option<usize> {
    let view = studio.view.as_ref()?;
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("event-log")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (index, event) in view.trace.iter().enumerate() {
                let filtered_out = studio
                    .selection
                    .step
                    .as_deref()
                    .is_some_and(|step| step != event.step);
                if filtered_out {
                    continue;
                }
                let selected = studio.selection.event == Some(index);
                ui.horizontal(|ui| {
                    let color = theme::event_color(&event.kind);
                    ui.label(RichText::new(theme::event_icon(&event.kind)).color(color));
                    ui.label(kit::mono(theme::clock(event.ts_ms)).color(theme::TEXT_MUTED));
                    ui.add_sized(
                        [96.0, 18.0],
                        egui::Label::new(kit::mono(&event.step)).truncate(),
                    );
                    let text = RichText::new(event.label()).color(theme::TEXT_PRIMARY);
                    if ui
                        .add(egui::Button::selectable(selected, text).frame_when_inactive(false))
                        .clicked()
                    {
                        clicked = Some(index);
                    }
                });
            }
        });
    clicked
}

fn centre_flow(ui: &mut Ui, studio: &mut Studio) {
    let Some(view) = &studio.view else {
        empty_state(ui);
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

/// Side panels: panel background, a border on the inside edge, comfortable padding.
fn side_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::BG_PANEL)
        .inner_margin(egui::Margin::same(12))
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
}

fn empty_state(ui: &mut Ui) {
    ui.centered_and_justified(|ui| {
        ui.label(
            RichText::new(format!(
                "{}\n\nSelect a card on the board, or create one with New.",
                icons::FLOW
            ))
            .size(15.0)
            .color(theme::TEXT_MUTED),
        );
    });
}
