//! The Playbooks window: edit every step of any playbook for this project. Changes are
//! saved as the project's override (`research/playbooks/<id>.toml`, committed with the
//! project) and can be reset to the built-in playbook.

use std::path::Path;

use egui::{RichText, Ui};
use rlab_core::project::playbook::{self, Playbook, Step};

use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;
use crate::ui::window::ToolWindow;
use rlab_core::types::StepKind;

const KINDS: [StepKind; 5] = [
    StepKind::Work,
    StepKind::Ask,
    StepKind::Run,
    StepKind::Gate,
    StepKind::Check,
];
const SUBAGENTS: [&str; 6] = [
    "",
    "data-auditor",
    "eval-runner",
    "lit-reviewer",
    "vram-planner",
    "code-reviewer",
];

/// A step being edited, with its lists as one-item-per-line text.
struct EditStep {
    step: Step,
    produces: String,
    ask: String,
    tools: String,
    gate: String,
}

impl EditStep {
    fn new(step: Step) -> EditStep {
        EditStep {
            produces: step.produces.join("\n"),
            ask: step.ask.join("\n"),
            tools: step.tools.join("\n"),
            gate: step.gate.map(|gate| gate.id().to_string()).unwrap_or_default(),
            step,
        }
    }

    fn finish(&self) -> Step {
        let lines = |text: &str| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut step = self.step.clone();
        step.produces = lines(&self.produces);
        step.ask = lines(&self.ask);
        step.tools = lines(&self.tools);
        step.gate = rlab_core::types::Gate::ALL
            .into_iter()
            .find(|gate| gate.id().eq_ignore_ascii_case(self.gate.trim()));
        step.subagent = step.subagent.filter(|name| !name.is_empty());
        step
    }
}

#[derive(Default)]
pub struct PlaybookEditor {
    pub open: bool,
    current: Option<String>,
    title: String,
    summary: String,
    steps: Vec<EditStep>,
    notice: Option<(String, bool)>,
}

impl PlaybookEditor {
    fn list(&mut self, ui: &mut Ui, root: &Path) {
        kit::section_label(ui, "Playbooks");
        let research = root.join("research");
        for id in playbook::bundled_ids() {
            ui.horizontal(|ui| {
                let selected = self.current.as_deref() == Some(id);
                if ui
                    .add(
                        egui::Button::selectable(
                            selected,
                            RichText::new(id).font(theme::medium(13.0)),
                        )
                        .frame_when_inactive(false),
                    )
                    .clicked()
                {
                    self.load(root, id);
                }
                if Playbook::has_override(&research, id) {
                    kit::pill(ui, "", "edited", theme::ACCENT);
                }
            });
        }
    }

    fn load(&mut self, root: &Path, id: &str) {
        match Playbook::for_project(&root.join("research"), id) {
            Ok(playbook) => {
                self.current = Some(id.to_string());
                self.title = playbook.title;
                self.summary = playbook.summary;
                self.steps = playbook.steps.into_iter().map(EditStep::new).collect();
                self.notice = None;
            }
            Err(err) => self.notice = Some((err.to_string(), true)),
        }
    }

    fn playbook(&self) -> Option<Playbook> {
        Some(Playbook {
            id: self.current.clone()?,
            title: self.title.clone(),
            summary: self.summary.clone(),
            steps: self.steps.iter().map(EditStep::finish).collect(),
        })
    }

    fn form(&mut self, ui: &mut Ui, root: &Path) {
        if self.current.is_none() {
            ui.label(kit::muted(
                "Pick a playbook to edit its steps. Edits apply to this project only.",
            ));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(kit::muted("Title"));
            ui.add(egui::TextEdit::singleline(&mut self.title).desired_width(260.0));
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.summary)
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("steps")
            .max_height(440.0)
            .show(ui, |ui| {
                let count = self.steps.len();
                for (index, step) in self.steps.iter_mut().enumerate() {
                    if let Some(chosen) = step_card(ui, index, count, step) {
                        action = Some((index, chosen));
                    }
                }
            });
        if let Some((index, chosen)) = action {
            self.apply(index, chosen);
        }
        self.footer(ui, root);
    }

    fn apply(&mut self, index: usize, action: StepAction) {
        match action {
            StepAction::Up if index > 0 => self.steps.swap(index, index - 1),
            StepAction::Down if index + 1 < self.steps.len() => self.steps.swap(index, index + 1),
            StepAction::Delete => {
                self.steps.remove(index);
            }
            StepAction::InsertAfter => {
                let step = Step {
                    id: format!("step-{}", self.steps.len() + 1),
                    title: "New step".to_string(),
                    kind: StepKind::Work,
                    summary: String::new(),
                    produces: Vec::new(),
                    tools: Vec::new(),
                    ask: Vec::new(),
                    gate: None,
                    subagent: None,
                };
                self.steps.insert(index + 1, EditStep::new(step));
            }
            _ => {}
        }
    }

    fn footer(&mut self, ui: &mut Ui, root: &Path) {
        let problems = self
            .playbook()
            .map(|playbook| playbook.problems())
            .unwrap_or_default();
        for problem in &problems {
            ui.label(RichText::new(format!("{}  {problem}", icons::WARNING)).color(theme::WARNING));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled_ui(problems.is_empty(), |ui| {
                    kit::primary_button(ui, icons::SAVE, "Save for this project")
                })
                .inner
                .clicked()
            {
                self.save(root);
            }
            if kit::button(ui, icons::UNDO, "Reset to built-in").clicked() {
                self.reset(root);
            }
        });
        ui.label(kit::muted("Saved to research/playbooks/, which is committed with the project (Settings → Commit settings). Cards already past a removed step keep their place.").size(11.5));
        if let Some((text, error)) = &self.notice {
            ui.label(RichText::new(text).color(if *error {
                theme::DANGER
            } else {
                theme::SUCCESS
            }));
        }
    }

    fn save(&mut self, root: &Path) {
        let Some(playbook) = self.playbook() else {
            return;
        };
        self.notice = Some(match playbook.save_override(&root.join("research")) {
            Ok(()) => (
                format!("Saved research/playbooks/{}.toml.", playbook.id),
                false,
            ),
            Err(err) => (err.to_string(), true),
        });
    }

    fn reset(&mut self, root: &Path) {
        let Some(id) = self.current.clone() else {
            return;
        };
        match Playbook::reset_override(&root.join("research"), &id) {
            Ok(()) => {
                self.load(root, &id);
                self.notice = Some(("Back to the built-in playbook.".to_string(), false));
            }
            Err(err) => self.notice = Some((err.to_string(), true)),
        }
    }
}

enum StepAction {
    Up,
    Down,
    Delete,
    InsertAfter,
}

fn step_card(ui: &mut Ui, index: usize, count: usize, edit: &mut EditStep) -> Option<StepAction> {
    let mut action = None;
    kit::card(false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::icon_chip(ui, theme::step_icon(edit.step.kind), theme::ACCENT, 24.0);
            ui.label(kit::muted(format!("{:02}", index + 1)));
            ui.add(egui::TextEdit::singleline(&mut edit.step.title).desired_width(220.0));
            ui.add(
                egui::TextEdit::singleline(&mut edit.step.id)
                    .desired_width(110.0)
                    .font(egui::TextStyle::Monospace),
            );
            egui::ComboBox::from_id_salt(("kind", index))
                .selected_text(theme::step_kind_name(edit.step.kind))
                .show_ui(ui, |ui| {
                    for kind in KINDS {
                        ui.selectable_value(&mut edit.step.kind, kind, theme::step_kind_name(kind));
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button(ui, icons::TRASH, "Delete step").clicked() {
                    action = Some(StepAction::Delete);
                }
                if index + 1 < count
                    && kit::icon_button(ui, icons::ARROW_FAT_DOWN, "Move down").clicked()
                {
                    action = Some(StepAction::Down);
                }
                if index > 0 && kit::icon_button(ui, icons::ARROW_FAT_UP, "Move up").clicked() {
                    action = Some(StepAction::Up);
                }
                if kit::icon_button(ui, icons::PLUS, "Add a step after this one").clicked() {
                    action = Some(StepAction::InsertAfter);
                }
            });
        });
        egui::CollapsingHeader::new(kit::muted("Details"))
            .id_salt(("details", index))
            .show(ui, |ui| step_details(ui, index, edit));
    });
    ui.add_space(4.0);
    action
}

fn step_details(ui: &mut Ui, index: usize, edit: &mut EditStep) {
    let field = |ui: &mut Ui, label: &str, text: &mut String, hint: &str| {
        ui.label(kit::muted(label).size(11.5));
        ui.add(
            egui::TextEdit::multiline(text)
                .hint_text(hint)
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
    };
    field(
        ui,
        "What the step is for (shown to the agent)",
        &mut edit.step.summary,
        "",
    );
    field(
        ui,
        "Files it must produce, one per line ({id} is the card id)",
        &mut edit.produces,
        "research/experiments/{id}/notes.md",
    );
    field(
        ui,
        "Questions the agent must ask you, one per line",
        &mut edit.ask,
        "Which metric matters most?",
    );
    field(
        ui,
        "Tools to use, one per line",
        &mut edit.tools,
        "rlab metrics ci",
    );
    ui.horizontal(|ui| {
        ui.label(kit::muted("Gate"));
        ui.add(
            egui::TextEdit::singleline(&mut edit.gate)
                .hint_text("G1, G2, G3, G4")
                .desired_width(60.0),
        );
        ui.label(kit::muted("Subagent"));
        let current = edit.step.subagent.clone().unwrap_or_default();
        egui::ComboBox::from_id_salt(("subagent", index))
            .selected_text(if current.is_empty() {
                "none"
            } else {
                current.as_str()
            })
            .show_ui(ui, |ui| {
                for name in SUBAGENTS {
                    let label = if name.is_empty() { "none" } else { name };
                    if ui.selectable_label(current == name, label).clicked() {
                        edit.step.subagent = Some(name.to_string());
                    }
                }
            });
    });
}

impl ToolWindow for PlaybookEditor {
    fn title(&self) -> String {
        format!("{}  Playbooks", icons::SLIDERS)
    }

    fn default_size(&self) -> [f32; 2] {
        [980.0, 680.0]
    }

    fn open_flag(&mut self) -> &mut bool {
        &mut self.open
    }

    fn body(&mut self, ui: &mut Ui, root: &Path) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(190.0);
                self.list(ui, root);
            });
            ui.separator();
            ui.vertical(|ui| self.form(ui, root));
        });
    }
}
