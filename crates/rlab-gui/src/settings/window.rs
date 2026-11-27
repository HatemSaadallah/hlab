//! The Settings window.

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};
use rlab_core::project::rules;

use crate::ui::theme;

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
    agent: crate::settings::agent_tab::AgentTab,
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

impl Settings {
    fn load(&mut self, root: &Path) {
        self.project_toml = read(&root.join("research/rlab.toml"));
        self.targets_toml = read(&rlab_core::runs::targets::project_targets_path(root));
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
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let commit = crate::ui::kit::button(ui, crate::ui::icons::GIT_COMMIT, "Commit settings")
                            .on_hover_text("Commit the project's shared settings so they sync");
                        if commit.clicked() {
                            self.message = Some(commit_settings(root));
                        }
                    });
                });
                ui.separator();
                match self.tab {
                    Tab::Agent => {
                        egui::ScrollArea::vertical()
                            .id_salt("agent-settings")
                            .show(ui, |ui| self.agent.show(ui, root));
                    }
                    Tab::Project => self.toml_editor(ui, root.join("research/rlab.toml"), true),
                    Tab::Targets => {
                        ui.label(crate::ui::kit::muted("Shared with the project. Your personal targets in ~/.config/rlab/targets.toml are also available; the project wins on a name clash.").size(11.5));
                        self.toml_editor(ui, rlab_core::runs::targets::project_targets_path(root), false);
                    }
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
            self.message = Some(match rlab_core::project::settings::validate_toml(text) {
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

fn commit_settings(root: &Path) -> (String, bool) {
    match rlab_core::git::commit_shared_config(root, "Update rlab project settings") {
        Ok(Some(hash)) => (
            format!("Committed {hash}. Push from the Git window to sync."),
            false,
        ),
        Ok(None) => (
            "Nothing to commit: the settings are already committed.".to_string(),
            false,
        ),
        Err(err) => (err.to_string(), true),
    }
}
