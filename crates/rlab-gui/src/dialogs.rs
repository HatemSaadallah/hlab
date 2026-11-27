//! The New card dialog and the Settings window.

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};
use rlab_core::card::Kind;
use rlab_core::rules;

use crate::theme;

#[derive(Default)]
pub struct NewCard {
    pub open: bool,
    kind: Option<Kind>,
    title: String,
    parent: String,
    pub error: Option<String>,
}

impl NewCard {
    /// Show the dialog. Returns the id of a card it created.
    pub fn show(&mut self, ctx: &egui::Context, root: &Path, sweeps: &[String]) -> Option<String> {
        let mut created = None;
        let mut open = self.open;
        egui::Window::new("New card")
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                let kind = self.kind.get_or_insert(Kind::Experiment);
                egui::ComboBox::from_label("Kind")
                    .selected_text(kind.name())
                    .show_ui(ui, |ui| {
                        for choice in Kind::ALL {
                            ui.selectable_value(
                                kind,
                                choice,
                                format!("{} {}", theme::kind_icon(choice), choice.name()),
                            );
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut self.title)
                        .hint_text("What is this card about?"),
                );
                if !sweeps.is_empty() {
                    egui::ComboBox::from_label("Part of sweep")
                        .selected_text(if self.parent.is_empty() {
                            "none"
                        } else {
                            &self.parent
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.parent, String::new(), "none");
                            for sweep in sweeps {
                                ui.selectable_value(&mut self.parent, sweep.clone(), sweep);
                            }
                        });
                }
                let ready = !self.title.trim().is_empty();
                if ui.add_enabled(ready, egui::Button::new("Create")).clicked() {
                    let parent = (!self.parent.is_empty()).then_some(self.parent.as_str());
                    match rlab_core::scaffold::new_card(root, *kind, &self.title, parent) {
                        Ok(card) => {
                            created = Some(card.meta.id);
                            self.title.clear();
                            self.error = None;
                        }
                        Err(err) => self.error = Some(err.to_string()),
                    }
                }
                if let Some(error) = &self.error {
                    ui.label(RichText::new(error).color(theme::RED));
                }
            });
        self.open = open && created.is_none();
        created
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Agent,
    Project,
    Targets,
    Rules,
}

/// Edits `research/rlab.toml`, `~/.config/rlab/targets.toml` and the rule packs, and
/// syncs the rules into the project.
#[derive(Default)]
pub struct Settings {
    pub open: bool,
    tab: Tab,
    loaded: bool,
    project_toml: String,
    targets_toml: String,
    pack: String,
    pack_text: String,
    message: Option<(String, bool)>,
    agent: crate::agent_settings::AgentTab,
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

impl Settings {
    fn load(&mut self, root: &Path) {
        self.project_toml = read(&root.join("research/rlab.toml"));
        self.targets_toml = rlab_core::runs::targets::targets_path()
            .map(|path| read(&path))
            .unwrap_or_default();
        self.loaded = true;
    }

    pub fn show(&mut self, ctx: &egui::Context, root: &Path) {
        if !self.open {
            self.loaded = false;
            return;
        }
        if !self.loaded {
            self.load(root);
        }
        let mut open = self.open;
        egui::Window::new("Settings")
            .open(&mut open)
            .default_size([720.0, 560.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, Tab::Agent, "Agent");
                    ui.selectable_value(&mut self.tab, Tab::Project, "Project (rlab.toml)");
                    ui.selectable_value(&mut self.tab, Tab::Targets, "Compute targets");
                    ui.selectable_value(&mut self.tab, Tab::Rules, "Rules");
                });
                ui.separator();
                match self.tab {
                    Tab::Agent => {
                        egui::ScrollArea::vertical()
                            .id_salt("agent-settings")
                            .show(ui, |ui| self.agent.show(ui));
                    }
                    Tab::Project => self.toml_editor(ui, root.join("research/rlab.toml"), true),
                    Tab::Targets => match rlab_core::runs::targets::targets_path() {
                        Some(path) => self.toml_editor(ui, path, false),
                        None => {
                            ui.label("HOME is not set, so there is no targets file.");
                        }
                    },
                    Tab::Rules => self.rules(ui, root),
                }
                if let Some((text, error)) = &self.message {
                    ui.label(RichText::new(text).color(if *error {
                        theme::RED
                    } else {
                        theme::GREEN
                    }));
                }
            });
        self.open = open;
    }

    fn toml_editor(&mut self, ui: &mut Ui, path: PathBuf, project: bool) {
        ui.label(
            RichText::new(path.display().to_string())
                .monospace()
                .small()
                .color(theme::TEXT_DIM),
        );
        let text = if project {
            &mut self.project_toml
        } else {
            &mut self.targets_toml
        };
        if !project && text.is_empty() {
            ui.weak("No targets yet. Example:\n[targets.cluster]\nkind = \"slurm\"\nhost = \"hpc-login\"\nworkdir = \"/work/me/rlab\"\ngres = \"gpu:1\"\ntime = \"04:00:00\"");
        }
        egui::ScrollArea::vertical()
            .id_salt(path.display().to_string())
            .max_height(380.0)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(text)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(20),
                );
            });
        if ui.button("Save").clicked() {
            self.message = Some(match rlab_core::settings::validate_toml(text) {
                Err(err) => (format!("Not saved, the TOML is invalid: {err}"), true),
                Ok(()) => save(&path, text),
            });
        }
    }

    fn rules(&mut self, ui: &mut Ui, root: &Path) {
        let global = rules::global_dir();
        let chosen = rules::project_packs(root).unwrap_or_default();
        ui.label("Packs this project uses are ticked; change them in the Project tab under [rules]. Click a pack to edit your global copy.");
        for name in rules::available(global.as_deref()) {
            let mark = if chosen.contains(&name) { "☑" } else { "☐" };
            if ui
                .selectable_label(self.pack == name, format!("{mark} {name}"))
                .clicked()
            {
                self.pack_text = rules::pack_text(global.as_deref(), &name).unwrap_or_default();
                self.pack = name;
            }
        }
        if !self.pack.is_empty() {
            ui.add(
                egui::TextEdit::multiline(&mut self.pack_text)
                    .desired_width(f32::INFINITY)
                    .desired_rows(10),
            );
            if ui.button(format!("Save {}", self.pack)).clicked() {
                self.message = Some(match &global {
                    Some(dir) => save(&dir.join(format!("{}.md", self.pack)), &self.pack_text),
                    None => ("HOME is not set.".to_string(), true),
                });
            }
        }
        if ui.button("Sync rules into this project").clicked() {
            if let Some(dir) = &global {
                let personal = std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join(".codex/AGENTS.md"));
                if let Err(err) = rules::ensure_global(dir, personal.as_deref()) {
                    self.message = Some((err.to_string(), true));
                    return;
                }
            }
            self.message = Some(match rules::sync(root, global.as_deref()) {
                Ok(_) => ("Rules skill and AGENTS.md updated.".to_string(), false),
                Err(err) => (err.to_string(), true),
            });
        }
    }
}

fn save(path: &Path, text: &str) -> (String, bool) {
    if let Some(parent) = path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        return (err.to_string(), true);
    }
    match std::fs::write(path, text) {
        Ok(()) => (format!("Saved {}", path.display()), false),
        Err(err) => (err.to_string(), true),
    }
}
