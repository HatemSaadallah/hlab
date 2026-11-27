//! The Git window: changed files with staging, a diff of the selected file, commit,
//! push and pull, and recent history. Everything goes through the user's own `git`.

use std::path::Path;
use std::sync::{Arc, Mutex};

use egui::{Color32, RichText, Ui};
use rlab_core::git::{self, Commit, FileChange, Status};

use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;
use crate::ui::window::ToolWindow;

const DIFF_LINES: usize = 3000;

#[derive(Default)]
pub struct GitWindow {
    pub open: bool,
    status: Option<Result<Status, String>>,
    log: Vec<Commit>,
    selected: Option<String>,
    diff: String,
    message: String,
    notice: Option<(String, bool)>,
    /// Result of a push or pull running in the background.
    remote: Arc<Mutex<Option<Result<String, String>>>>,
    remote_running: bool,
}

/// Branch and number of changed files, for the top bar.
pub fn summary(root: &Path) -> Option<(String, usize)> {
    let status = git::status(root).ok()?;
    Some((status.branch, status.changes.len()))
}

impl GitWindow {
    pub fn refresh(&mut self, root: &Path) {
        self.status = Some(git::status(root).map_err(|err| err.to_string()));
        self.log = git::log(root, 15).unwrap_or_default();
        self.load_diff(root);
    }

    fn load_diff(&mut self, root: &Path) {
        let change = self.selected.as_ref().and_then(|path| self.change(path));
        self.diff = match change {
            Some(change) => git::diff(root, &change).unwrap_or_else(|err| err.to_string()),
            None => String::new(),
        };
    }

    fn change(&self, path: &str) -> Option<FileChange> {
        let Some(Ok(status)) = &self.status else {
            return None;
        };
        status
            .changes
            .iter()
            .find(|change| change.path == path)
            .cloned()
    }

    fn contents(&mut self, ui: &mut Ui, root: &Path) {
        let status = match &self.status {
            Some(Ok(status)) => status.clone(),
            Some(Err(_)) | None => {
                self.not_a_repository(ui, root);
                return;
            }
        };
        self.header(ui, root, &status);
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(330.0);
                self.file_list(ui, root, &status);
                ui.add_space(8.0);
                self.commit_box(ui, root, &status);
            });
            ui.separator();
            ui.vertical(|ui| self.diff_view(ui));
        });
        ui.separator();
        self.history(ui);
    }

    fn not_a_repository(&mut self, ui: &mut Ui, root: &Path) {
        ui.label("This project is not a git repository yet.");
        if kit::primary_button(ui, icons::GIT_BRANCH, "Initialise git").clicked() {
            let initialised =
                git::init_if_needed(root).and_then(|_| git::install_commit_hook(root));
            self.notice = Some(match initialised {
                Ok(_) => (
                    "Initialised a repository on branch main.".to_string(),
                    false,
                ),
                Err(err) => (err.to_string(), true),
            });
            self.refresh(root);
        }
        self.show_notice(ui);
    }

    fn header(&mut self, ui: &mut Ui, root: &Path, status: &Status) {
        ui.horizontal(|ui| {
            kit::pill(ui, icons::GIT_BRANCH, &status.branch, theme::ACCENT);
            match &status.upstream {
                Some(upstream) => {
                    ui.label(kit::mono(upstream));
                    ui.label(kit::muted(format!(
                        "{} {}  {} {}",
                        icons::ARROW_UP,
                        status.ahead,
                        icons::ARROW_DOWN,
                        status.behind
                    )));
                }
                None => {
                    ui.label(kit::muted("no upstream branch"));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button(ui, icons::REFRESH, "Refresh").clicked() {
                    self.refresh(root);
                }
                if self.remote_running {
                    ui.add(egui::Spinner::new());
                } else {
                    if kit::button(ui, icons::ARROW_UP, "Push").clicked() {
                        self.run_remote(root, ui.ctx(), git::push);
                    }
                    if kit::button(ui, icons::ARROW_DOWN, "Pull").clicked() {
                        self.run_remote(root, ui.ctx(), git::pull);
                    }
                }
            });
        });
        self.show_notice(ui);
    }

    fn file_list(&mut self, ui: &mut Ui, root: &Path, status: &Status) {
        kit::section_label(ui, &format!("Changes ({})", status.changes.len()));
        if status.changes.is_empty() {
            ui.label(kit::muted("Nothing to commit. The working tree is clean."));
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("git-files")
            .max_height(300.0)
            .show(ui, |ui| {
                for change in &status.changes {
                    ui.horizontal(|ui| {
                        let mut staged = change.staged();
                        if ui
                            .checkbox(&mut staged, "")
                            .on_hover_text("Include in the next commit")
                            .changed()
                        {
                            let outcome = if staged {
                                git::stage(root, &change.path)
                            } else {
                                git::unstage(root, &change.path)
                            };
                            if let Err(err) = outcome {
                                self.notice = Some((err.to_string(), true));
                            }
                            self.refresh(root);
                        }
                        let (letter, color) = change_badge(change);
                        ui.label(RichText::new(letter).monospace().color(color));
                        let selected = self.selected.as_deref() == Some(change.path.as_str());
                        let label = RichText::new(&change.path).monospace().size(12.0);
                        if ui
                            .add(
                                egui::Button::selectable(selected, label)
                                    .frame_when_inactive(false),
                            )
                            .clicked()
                        {
                            self.selected = Some(change.path.clone());
                            self.load_diff(root);
                        }
                    });
                }
            });
    }

    fn commit_box(&mut self, ui: &mut Ui, root: &Path, status: &Status) {
        let staged = status
            .changes
            .iter()
            .filter(|change| change.staged())
            .count();
        kit::section_label(ui, "Commit");
        ui.add(
            egui::TextEdit::multiline(&mut self.message)
                .hint_text("What changed and why")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.horizontal(|ui| {
            if kit::button(ui, icons::PLUS, "Stage all").clicked() {
                for change in status.changes.iter().filter(|change| !change.staged()) {
                    if let Err(err) = git::stage(root, &change.path) {
                        self.notice = Some((err.to_string(), true));
                    }
                }
                self.refresh(root);
            }
            let ready = staged > 0 && !self.message.trim().is_empty();
            let label = format!("Commit {staged} file{}", if staged == 1 { "" } else { "s" });
            if ui
                .add_enabled_ui(ready, |ui| {
                    kit::primary_button(ui, icons::GIT_COMMIT, &label)
                })
                .inner
                .clicked()
            {
                self.notice = Some(match git::commit(root, self.message.trim()) {
                    Ok(hash) => {
                        self.message.clear();
                        (format!("Committed {hash}."), false)
                    }
                    Err(err) => (err.to_string(), true),
                });
                self.refresh(root);
            }
        });
    }

    fn diff_view(&self, ui: &mut Ui) {
        let Some(path) = &self.selected else {
            ui.label(kit::muted("Select a file to see its changes."));
            return;
        };
        ui.label(kit::mono(path));
        egui::ScrollArea::both()
            .id_salt("git-diff")
            .max_height(420.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for line in self.diff.lines().take(DIFF_LINES) {
                    ui.label(diff_line(line));
                }
            });
    }

    fn history(&self, ui: &mut Ui) {
        egui::CollapsingHeader::new(
            RichText::new(format!("{}  Recent commits", icons::CLOCK)).font(theme::medium(13.0)),
        )
        .default_open(false)
        .show(ui, |ui| {
            if self.log.is_empty() {
                ui.label(kit::muted("No commits yet."));
            }
            for commit in &self.log {
                ui.horizontal(|ui| {
                    ui.label(kit::mono(&commit.hash).color(theme::ACCENT));
                    ui.label(&commit.subject);
                    ui.label(kit::muted(format!("{} · {}", commit.author, commit.when)).size(11.5));
                });
            }
        });
    }

    fn run_remote(
        &mut self,
        root: &Path,
        ctx: &egui::Context,
        action: fn(&Path) -> rlab_core::Result<String>,
    ) {
        self.remote_running = true;
        let slot = Arc::clone(&self.remote);
        let root = root.to_path_buf();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let outcome = action(&root).map_err(|err| err.to_string());
            *slot.lock().expect("git lock") = Some(outcome);
            ctx.request_repaint();
        });
    }

    fn collect_remote(&mut self, root: &Path) {
        let finished = self.remote.lock().expect("git lock").take();
        if let Some(outcome) = finished {
            self.remote_running = false;
            self.notice = Some(match outcome {
                Ok(_) => ("Done.".to_string(), false),
                Err(err) => (err, true),
            });
            self.refresh(root);
        }
    }

    fn show_notice(&self, ui: &mut Ui) {
        if let Some((text, error)) = &self.notice {
            ui.label(RichText::new(text).color(if *error {
                theme::DANGER
            } else {
                theme::SUCCESS
            }));
        }
    }
}

fn change_badge(change: &FileChange) -> (&'static str, Color32) {
    match change.describe() {
        "untracked" | "added" => ("A", theme::SUCCESS),
        "deleted" => ("D", theme::DANGER),
        "renamed" => ("R", theme::INFO),
        _ => ("M", theme::WARNING),
    }
}

fn diff_line(line: &str) -> RichText {
    let text = RichText::new(line).monospace().size(12.0);
    if line.starts_with("+++")
        || line.starts_with("---")
        || line.starts_with("diff ")
        || line.starts_with("index ")
    {
        text.color(theme::TEXT_MUTED)
    } else if line.starts_with('+') {
        text.color(theme::SUCCESS)
            .background_color(theme::SUCCESS.gamma_multiply(0.08))
    } else if line.starts_with('-') {
        text.color(theme::DANGER)
            .background_color(theme::DANGER.gamma_multiply(0.08))
    } else if line.starts_with("@@") {
        text.color(theme::ACCENT)
    } else {
        text.color(theme::TEXT_SECONDARY)
    }
}

impl ToolWindow for GitWindow {
    fn title(&self) -> String {
        format!("{}  Git", icons::GIT_BRANCH)
    }

    fn default_size(&self) -> [f32; 2] {
        [980.0, 620.0]
    }

    fn open_flag(&mut self) -> &mut bool {
        &mut self.open
    }

    fn prepare(&mut self, root: &Path) {
        if self.status.is_none() {
            self.refresh(root);
        }
        self.collect_remote(root);
    }

    fn body(&mut self, ui: &mut Ui, root: &Path) {
        self.contents(ui, root);
    }
}
