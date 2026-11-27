//! Opening and creating projects: recent projects, the folder picker, the New project
//! dialog and the welcome screen shown when no project is open.

use std::path::{Path, PathBuf};
use std::process::Command;

use egui::{RichText, Ui};

use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;

const RECENT_LIMIT: usize = 10;

fn recent_path() -> Option<PathBuf> {
    rlab_core::project::rules::global_dir()
        .and_then(|rules| rules.parent().map(|dir| dir.join("recent.json")))
}

/// Recently opened projects, newest first, keeping only folders that still exist.
pub fn recent() -> Vec<PathBuf> {
    let Some(text) = recent_path().and_then(|path| std::fs::read_to_string(path).ok()) else {
        return Vec::new();
    };
    let paths: Vec<PathBuf> = serde_json::from_str(&text).unwrap_or_default();
    paths.into_iter().filter(|path| is_project(path)).collect()
}

/// Put `root` first in the recent list. A failure to save only loses the list.
pub fn remember(root: &Path) -> Result<(), String> {
    let Some(path) = recent_path() else {
        return Ok(());
    };
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut paths = recent();
    paths.retain(|known| known != &root);
    paths.insert(0, root);
    paths.truncate(RECENT_LIMIT);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let text = serde_json::to_string_pretty(&paths).map_err(|err| err.to_string())?;
    std::fs::write(&path, text).map_err(|err| err.to_string())
}

pub fn is_project(path: &Path) -> bool {
    path.join("research").is_dir()
}

/// Ask for a folder with the desktop's picker (zenity). `None` if cancelled or zenity
/// is not installed; the dialogs also accept a typed path.
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    let output = Command::new("zenity")
        .args(["--file-selection", "--directory", "--title", title])
        .output()
        .ok()?;
    let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !chosen.is_empty()).then(|| PathBuf::from(chosen))
}

/// What the researcher asked for in the project menu, dialog or welcome screen.
pub enum Request {
    Open(PathBuf),
    Create(PathBuf),
}

#[derive(Default)]
pub struct NewProject {
    pub open: bool,
    name: String,
    parent: String,
    error: Option<String>,
}

impl NewProject {
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Request> {
        if self.parent.is_empty() {
            self.parent = default_parent().display().to_string();
        }
        let mut request = None;
        let mut open = self.open;
        egui::Window::new("New research project")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.label(kit::muted(
                    "Creates a uv Python package, the research/ folders, and the rules skill.",
                ));
                ui.add_space(6.0);
                kit::section_label(ui, "Name");
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("e.g. lr-warmup-study")
                        .desired_width(f32::INFINITY),
                );
                kit::section_label(ui, "Location");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.parent).desired_width(320.0));
                    if kit::button(ui, icons::FOLDER, "Browse").clicked()
                        && let Some(folder) = pick_folder("Where should the project go?")
                    {
                        self.parent = folder.display().to_string();
                    }
                });
                let target = PathBuf::from(self.parent.trim()).join(self.name.trim());
                ui.label(kit::mono(target.display().to_string()));
                ui.add_space(8.0);
                let ready = !self.name.trim().is_empty() && !self.parent.trim().is_empty();
                if ui
                    .add_enabled_ui(ready, |ui| {
                        kit::primary_button(ui, icons::PLUS, "Create project")
                    })
                    .inner
                    .clicked()
                {
                    if is_project(&target) {
                        self.error = Some(
                            "That folder is already an rlab project; open it instead.".to_string(),
                        );
                    } else {
                        request = Some(Request::Create(target));
                    }
                }
                if let Some(error) = &self.error {
                    ui.label(RichText::new(error).color(theme::DANGER));
                }
            });
        self.open = open && request.is_none();
        if request.is_some() {
            self.name.clear();
            self.error = None;
        }
        request
    }
}

fn default_parent() -> PathBuf {
    std::env::var_os("HOME").map_or_else(
        || PathBuf::from("."),
        |home| PathBuf::from(home).join("research"),
    )
}

/// Ask for a folder and open it, or set it up as a project if it is not one yet.
pub fn open_with_picker() -> Option<Request> {
    let folder = pick_folder("Open a research project")?;
    if is_project(&folder) {
        Some(Request::Open(folder))
    } else {
        Some(Request::Create(folder))
    }
}

/// The project switcher in the top bar.
pub fn menu(ui: &mut Ui, label: &str, new_project: &mut NewProject) -> Option<Request> {
    let mut request = None;
    let button = egui::Button::new(
        RichText::new(format!(
            "{}  {label}  {}",
            icons::FOLDER,
            icons::CARET_RIGHT
        ))
        .color(theme::TEXT_SECONDARY),
    )
    .frame(false);
    egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
        ui.set_min_width(260.0);
        if ui
            .button(format!("{}  New project…", icons::PLUS))
            .clicked()
        {
            new_project.open = true;
            ui.close();
        }
        if ui
            .button(format!("{}  Open project…", icons::FOLDER))
            .clicked()
        {
            request = open_with_picker();
            ui.close();
        }
        let recent = recent();
        if !recent.is_empty() {
            ui.separator();
            kit::section_label(ui, "Recent");
            for path in recent {
                if recent_button(ui, &path).clicked() {
                    request = Some(Request::Open(path));
                    ui.close();
                }
            }
        }
    });
    request
}

fn recent_button(ui: &mut Ui, path: &Path) -> egui::Response {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    ui.button(format!("{}  {name}", icons::CLOCK))
        .on_hover_text(path.display().to_string())
}

/// Shown in place of the studio when no project is open.
pub fn welcome(ui: &mut Ui, new_project: &mut NewProject) -> Option<Request> {
    let mut request = None;
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.18).max(40.0));
        kit::icon_chip(ui, icons::SPARKLE, theme::ACCENT, 56.0);
        ui.add_space(14.0);
        ui.label(
            RichText::new("rlab studio")
                .font(theme::semibold(26.0))
                .color(theme::TEXT_PRIMARY),
        );
        ui.label(kit::muted("Traceable, gated AI research with coding agents.").size(14.0));
        ui.add_space(22.0);
        ui.horizontal(|ui| {
            let width = 320.0;
            ui.add_space((ui.available_width() - width).max(0.0) / 2.0);
            if kit::primary_button(ui, icons::PLUS, "New project").clicked() {
                new_project.open = true;
            }
            if kit::button(ui, icons::FOLDER, "Open project").clicked() {
                request = open_with_picker();
            }
        });
        let recent = recent();
        if !recent.is_empty() {
            ui.add_space(26.0);
            kit::section_label(ui, "Recent projects");
            for path in recent {
                if recent_button(ui, &path).clicked() {
                    request = Some(Request::Open(path));
                }
            }
        }
    });
    request
}
