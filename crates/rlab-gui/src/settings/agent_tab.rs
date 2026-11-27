//! Settings → Agent: model, effort, permissions, billing, and Claude Code sign-in.

use std::process::Command;
use std::sync::{Arc, Mutex};

use egui::{RichText, Ui};
use std::path::Path;

use rlab_core::project::settings::{AgentPrefs, AgentSettings, load_prefs, save_prefs};
use serde_json::Value;

use crate::agent::api_key;
use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;

const MODELS: [(&str, &str); 5] = [
    ("default", "Claude Code's default for your plan"),
    ("fable", "Claude's Fable model alias"),
    ("opus", "Most capable; slower and uses more of your limit"),
    ("sonnet", "Balanced speed and quality"),
    ("haiku", "Fastest and lightest; good for simple steps"),
];
const EFFORTS: [&str; 6] = ["default", "low", "medium", "high", "xhigh", "max"];
const PERMISSIONS: [(&str, &str); 3] = [
    (
        "acceptEdits",
        "Edits files freely; asks before shell commands and anything risky",
    ),
    ("default", "Asks before every edit and command"),
    ("plan", "Read-only: plans and explains, changes nothing"),
];

type Shared<T> = Arc<Mutex<Option<T>>>;

#[derive(Default)]
pub struct AgentTab {
    /// Shared with the project: `[agents]` in research/rlab.toml.
    shared: Option<AgentSettings>,
    /// Personal: the API key command, in ~/.config/rlab.
    personal: Option<AgentPrefs>,
    auth: Shared<Result<Value, String>>,
    checking: bool,
    api_key: String,
    message: Option<(String, bool)>,
}

impl AgentTab {
    pub fn show(&mut self, ui: &mut Ui, root: &Path) {
        let shared = self
            .shared
            .get_or_insert_with(|| rlab_core::project::settings::load(root).unwrap_or_default());
        ui.label(kit::muted("Saved in research/rlab.toml, so the project and everyone working on it use the same settings. Commit it to sync.").size(11.5));
        let mut changed = false;
        kit::section_label(ui, "Model");
        changed |= model_choice(ui, &mut shared.model);
        kit::section_label(ui, "Effort (thinking depth)");
        changed |= effort_choice(ui, &mut shared.effort);
        kit::section_label(ui, "Permissions");
        changed |= permission_choice(ui, &mut shared.permission_mode);
        kit::section_label(ui, "Agents at once");
        changed |= ui
            .add(egui::Slider::new(&mut shared.max_sessions, 1..=8))
            .changed();
        kit::section_label(ui, "Billing");
        changed |= self.billing(ui);
        if changed && let Some(shared) = &self.shared {
            self.message = Some(
                match rlab_core::project::settings::save_agents(root, shared) {
                    Ok(()) => (
                        "Saved to research/rlab.toml. New agent sessions use these settings."
                            .to_string(),
                        false,
                    ),
                    Err(err) => (err.to_string(), true),
                },
            );
        }
        kit::section_label(ui, "Claude Code sign-in");
        self.auth_section(ui);
        if let Some((text, error)) = &self.message {
            ui.add_space(6.0);
            let color = if *error {
                theme::DANGER
            } else {
                theme::SUCCESS
            };
            ui.label(RichText::new(text).color(color));
        }
    }

    fn billing(&mut self, ui: &mut Ui) -> bool {
        let (Some(shared), personal) = (
            self.shared.as_mut(),
            self.personal.get_or_insert_with(load_prefs),
        ) else {
            return false;
        };
        let mut changed = false;
        changed |= ui
            .radio_value(
                &mut shared.use_api_key,
                false,
                "Claude subscription (Pro/Max): no extra cost",
            )
            .changed();
        changed |= ui
            .radio_value(
                &mut shared.use_api_key,
                true,
                "Anthropic API key: billed per token",
            )
            .changed();
        if !shared.use_api_key {
            return changed;
        }
        let mut personal_changed = false;
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.api_key)
                    .password(true)
                    .hint_text("sk-ant-… paste to save")
                    .desired_width(200.0),
            );
            if kit::button(ui, icons::KEY, "Save key").clicked() {
                match api_key::save(&self.api_key) {
                    Ok(helper) => {
                        personal.api_key_command = helper;
                        self.api_key.clear();
                        personal_changed = true;
                    }
                    Err(err) => self.message = Some((err, true)),
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(kit::muted("or a command that prints it:"));
            let edit = egui::TextEdit::singleline(&mut personal.api_key_command)
                .hint_text("pass show anthropic")
                .desired_width(200.0);
            personal_changed |= ui.add(edit).lost_focus();
        });
        ui.label(kit::muted("The key is personal: stored in ~/.config/rlab, readable only by you, never in the project.").size(11.5));
        if personal_changed {
            self.message = Some(match save_prefs(personal) {
                Ok(()) => ("API key saved for this machine.".to_string(), false),
                Err(err) => (err.to_string(), true),
            });
        }
        changed
    }

    fn auth_section(&mut self, ui: &mut Ui) {
        let status = self.auth.lock().expect("auth lock").clone();
        if status.is_none() && !self.checking {
            self.refresh(ui.ctx());
        }
        kit::card(false).show(ui, |ui| {
            ui.set_width(ui.available_width());
            match &status {
                None => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label(kit::muted("Checking sign-in…"));
                    });
                }
                Some(Ok(info)) => auth_details(ui, info),
                Some(Err(err)) => {
                    ui.label(
                        RichText::new(format!("{}  {err}", icons::WARNING)).color(theme::DANGER),
                    );
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if kit::primary_button(ui, icons::USER, "Sign in…")
                    .on_hover_text("Opens a terminal running `claude auth login`")
                    .clicked()
                {
                    self.message = Some(open_terminal(&["claude", "auth", "login"]));
                }
                if kit::button(ui, icons::REFRESH, "Refresh").clicked() {
                    self.refresh(ui.ctx());
                }
                if kit::button(ui, "", "Sign out").clicked() {
                    self.message = Some(open_terminal(&["claude", "auth", "logout"]));
                }
            });
        });
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.checking = true;
        *self.auth.lock().expect("auth lock") = None;
        let slot = Arc::clone(&self.auth);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let outcome = auth_status();
            *slot.lock().expect("auth lock") = Some(outcome);
            ctx.request_repaint();
        });
    }
}

fn model_choice(ui: &mut Ui, model: &mut String) -> bool {
    let mut changed = false;
    for (value, description) in MODELS {
        let response = ui.radio_value(
            model,
            value.to_string(),
            RichText::new(value).font(theme::medium(13.0)),
        );
        ui.label(kit::muted(description).size(11.5));
        changed |= response.changed();
    }
    ui.horizontal(|ui| {
        ui.label(kit::muted("or a model id:"));
        changed |= ui
            .add(egui::TextEdit::singleline(model).desired_width(220.0))
            .lost_focus();
    });
    changed
}

fn effort_choice(ui: &mut Ui, effort: &mut String) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for value in EFFORTS {
            changed |= ui
                .selectable_value(effort, value.to_string(), value)
                .changed();
        }
    });
    ui.label(kit::muted("Higher effort thinks longer: better on hard analysis, slower and uses more of your limit.").size(11.5));
    changed
}

fn permission_choice(ui: &mut Ui, mode: &mut String) -> bool {
    let mut changed = false;
    for (value, description) in PERMISSIONS {
        changed |= ui
            .radio_value(
                mode,
                value.to_string(),
                RichText::new(value).font(theme::medium(13.0)),
            )
            .changed();
        ui.label(kit::muted(description).size(11.5));
    }
    changed
}

fn auth_details(ui: &mut Ui, info: &Value) {
    let signed_in = info["loggedIn"].as_bool().unwrap_or(false);
    if !signed_in {
        kit::pill(ui, icons::WARNING, "Not signed in", theme::WARNING);
        ui.label(kit::muted("Sign in to use your Claude subscription."));
        return;
    }
    kit::pill(ui, icons::CHECK_CIRCLE, "Signed in", theme::SUCCESS);
    let field = |key: &str| info[key].as_str().unwrap_or("").to_string();
    let rows = [
        ("Account", field("email")),
        ("Organization", field("orgName")),
        ("Method", field("authMethod")),
        (
            "Expires",
            field("loginExpiresAt").chars().take(10).collect(),
        ),
    ];
    egui::Grid::new("auth")
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for (label, value) in rows {
                if value.is_empty() {
                    continue;
                }
                ui.label(kit::muted(label));
                ui.label(value);
                ui.end_row();
            }
        });
}

fn auth_status() -> Result<Value, String> {
    let output = Command::new("claude")
        .args(["auth", "status", "--json"])
        .output()
        .map_err(|err| format!("cannot run claude: {err}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(text.trim())
        .map_err(|err| format!("unexpected output from `claude auth status`: {err}"))
}

/// Run an interactive command in the desktop's terminal.
pub fn open_terminal(command: &[&str]) -> (String, bool) {
    for terminal in ["x-terminal-emulator", "gnome-terminal", "xterm"] {
        let mut launcher = Command::new(terminal);
        if terminal == "gnome-terminal" {
            launcher.arg("--");
        } else {
            launcher.arg("-e");
        }
        if launcher.args(command).spawn().is_ok() {
            return (
                format!(
                    "Opened a terminal running `{}`. Press Refresh when done.",
                    command.join(" ")
                ),
                false,
            );
        }
    }
    (
        format!("No terminal found. Run `{}` yourself.", command.join(" ")),
        true,
    )
}
