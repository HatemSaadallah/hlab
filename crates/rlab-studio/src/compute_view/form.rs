//! Adding or editing a compute target (a Slurm cluster or an SSH server), testing the
//! connection, and removing one. Saved for all projects (`~/.config/rlab/targets.toml`) or
//! for this project only (`research/targets.toml`), with the VPN the connection needs.

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::runs::{target_edit, targets};
use rlab_core::types::TargetKind;

use super::vpn::{Scope, VpnFields};
use super::{Load, Selected, card};
use crate::Studio;

/// The fields, in the order shown: (key, label, placeholder, Slurm only).
const FIELDS: [(&str, &str, &str, bool); 11] = [
    ("name", "Name", "hpc", false),
    (
        "label",
        "Label (optional)",
        "whose account, e.g. Hatem",
        false,
    ),
    (
        "host",
        "SSH login",
        "you@cluster.university.edu or an alias from ~/.ssh/config",
        false,
    ),
    ("workdir", "Work folder", "/home/you/rlab", false),
    (
        "env_setup",
        "Before each run",
        "module load cuda; export PATH=$HOME/.local/bin:$PATH",
        false,
    ),
    ("partition", "Partition", "gpu", true),
    ("qos", "QoS (optional)", "normal", true),
    ("gres", "GPU request", "gpu:a100:1", true),
    ("time", "Time limit", "04:00:00", true),
    ("mem", "Memory", "32G", true),
    ("cpus", "CPUs", "8", true),
];

pub struct TargetForm {
    /// The name of the target being edited, or `None` for a new one.
    editing: Option<String>,
    kind: TargetKind,
    inputs: Vec<Entity<InputState>>,
    pub(super) vpn: VpnFields,
    pub(super) scope: Scope,
}

impl Studio {
    pub(super) fn open_target_form(
        &mut self,
        editing: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let existing = editing
            .as_deref()
            .and_then(|name| self.target(name).cloned())
            .unwrap_or_default();
        let value = |key: &str| -> String {
            match key {
                "name" => editing.clone().unwrap_or_default(),
                "label" => existing.label.clone().unwrap_or_default(),
                "host" => existing.host.clone().unwrap_or_default(),
                "workdir" => existing.workdir.clone().unwrap_or_default(),
                "env_setup" => existing.env_setup.clone().unwrap_or_default(),
                "partition" => existing.partition.clone().unwrap_or_default(),
                "qos" => existing.qos.clone().unwrap_or_default(),
                "gres" => existing.gres.clone().unwrap_or_default(),
                "time" => existing.time.clone().unwrap_or_default(),
                "mem" => existing.mem.clone().unwrap_or_default(),
                _ => existing
                    .cpus
                    .map(|cpus| cpus.to_string())
                    .unwrap_or_default(),
            }
        };
        let inputs = FIELDS
            .iter()
            .map(|(key, _, placeholder, _)| {
                let current = value(key);
                cx.new(|cx| {
                    let mut state = InputState::new(window, cx).placeholder(*placeholder);
                    state.set_value(current, window, cx);
                    state
                })
            })
            .collect();
        let kind = if editing.is_some() {
            existing.kind
        } else {
            TargetKind::Slurm
        };
        let vpn = VpnFields::new(existing.vpn.as_ref(), window, cx);
        let scope = editing
            .as_deref()
            .map_or(Scope::Everywhere, |name| self.scope_of(name));
        self.compute.form = Some(TargetForm {
            editing,
            kind,
            inputs,
            vpn,
            scope,
        });
        self.compute.message = None;
    }

    pub(super) fn target_form(&self, cx: &mut Context<Self>) -> Div {
        let Some(form) = &self.compute.form else {
            return div();
        };
        let theme = cx.theme().clone();
        let title = if form.editing.is_some() {
            "Edit compute"
        } else {
            "Add compute"
        };
        let kind_button = |kind: TargetKind, cx: &mut Context<Self>| {
            let button = Button::new(SharedString::from(format!("form-kind-{}", kind.name())))
                .label(kind.label())
                .on_click(cx.listener(move |studio, _, _, cx| {
                    if let Some(form) = studio.compute.form.as_mut() {
                        form.kind = kind;
                    }
                    cx.notify();
                }));
            if form.kind == kind {
                button.primary()
            } else {
                button
            }
        };
        let mut section = card(cx).gap_3().child(div().text_lg().child(title)).child(
            div()
                .h_flex()
                .gap_2()
                .child(kind_button(TargetKind::Slurm, cx))
                .child(kind_button(TargetKind::Ssh, cx)),
        );
        for ((_, label, _, slurm_only), input) in FIELDS.iter().zip(&form.inputs) {
            if *slurm_only && form.kind != TargetKind::Slurm {
                continue;
            }
            section = section.child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(*label),
                    )
                    .child(Input::new(input)),
            );
        }
        section
            .child(self.vpn_form_fields(&form.vpn, cx))
            .child(self.scope_buttons(form.scope, cx))
            .child(div().text_xs().text_color(theme.muted_foreground).child("rlab connects with your SSH key through the system ssh; it never stores passwords or keys."))
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(Button::new("form-test").label("Test connection").on_click(cx.listener(|studio, _, _, cx| {
                        studio.test_connection(cx);
                        cx.notify();
                    })))
                    .child(Button::new("form-save").primary().label("Save").on_click(cx.listener(|studio, _, _, cx| {
                        studio.save_target_form(cx);
                        cx.notify();
                    })))
                    .child(Button::new("form-cancel").ghost().label("Cancel").on_click(cx.listener(|studio, _, _, cx| {
                        studio.compute.form = None;
                        cx.notify();
                    }))),
            )
    }

    fn form_value(&self, key: &str, cx: &App) -> String {
        let Some(form) = &self.compute.form else {
            return String::new();
        };
        let index = FIELDS
            .iter()
            .position(|(field, ..)| *field == key)
            .expect("a known field");
        form.inputs[index].read(cx).value().trim().to_string()
    }

    fn test_connection(&mut self, cx: &mut Context<Self>) {
        let host = self.form_value("host", cx);
        if host.is_empty() {
            self.compute.message = Some(("Enter the SSH login first.".to_string(), true));
            return;
        }
        self.compute.message = Some((format!("Connecting to {host}…"), false));
        self.in_background(
            cx,
            move || rlab_core::compute::ssh(&host, "hostname"),
            |panel, load| {
                panel.message = Some(match load {
                    Load::Ready(name, _) => (format!("Connected: {}", name.trim()), false),
                    Load::Failed(err) => (err, true),
                    Load::Loading => return,
                });
            },
        );
    }

    fn save_target_form(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &self.compute.form else {
            return;
        };
        let text = |key: &str| Some(self.form_value(key, cx)).filter(|value| !value.is_empty());
        let slurm = form.kind == TargetKind::Slurm;
        let cpus = match text("cpus")
            .filter(|_| slurm)
            .map(|value| value.parse::<u32>())
        {
            Some(Err(_)) => {
                self.compute.message = Some(("CPUs must be a whole number.".to_string(), true));
                return;
            }
            Some(Ok(cpus)) => Some(cpus),
            None => None,
        };
        let target = targets::Target {
            label: text("label"),
            kind: form.kind,
            host: text("host"),
            workdir: text("workdir"),
            env_setup: text("env_setup"),
            partition: text("partition").filter(|_| slurm),
            qos: text("qos").filter(|_| slurm),
            vpn: form.vpn.vpn(cx),
            gres: text("gres").filter(|_| slurm),
            time: text("time").filter(|_| slurm),
            mem: text("mem").filter(|_| slurm),
            cpus,
            ..targets::Target::default()
        };
        let name = self.form_value("name", cx);
        let scope = form.scope;
        let Some(path) = self.scope_path(scope) else {
            self.compute.message =
                Some(("Neither XDG_CONFIG_HOME nor HOME is set.".to_string(), true));
            return;
        };
        // Renamed or moved to the other file: drop the old entry once the new one is saved.
        let moved_from = form
            .editing
            .clone()
            .filter(|old| *old != name || self.scope_of(old) != scope)
            .and_then(|old| Some((self.scope_path(self.scope_of(&old))?, old)));
        let saved = target_edit::save(&path, &name, &target).and_then(|()| match &moved_from {
            Some((old_path, old)) => target_edit::remove(old_path, old),
            None => Ok(()),
        });
        match saved {
            Ok(()) => {
                self.compute.form = None;
                self.compute.slurm.remove(&name);
                let place = scope.label().to_lowercase();
                self.compute.message = Some((format!("Saved {name} for {place}."), false));
                self.reload_targets();
                self.recheck_vpn(&name, cx);
                self.select_compute(Selected::Target(name), cx);
            }
            Err(err) => self.compute.message = Some((err.to_string(), true)),
        }
    }

    pub(super) fn remove_target(&mut self, name: &str) {
        self.compute.confirm_remove = None;
        let Some(path) = self.scope_path(self.scope_of(name)) else {
            return;
        };
        match target_edit::remove(&path, name) {
            Ok(()) => {
                self.compute.slurm.remove(name);
                self.compute.browse.remove(name);
                self.compute.vpn_states.remove(name);
                self.compute.selected = None;
                self.compute.message = Some((
                    format!("Removed {name}. Runs that used it keep their records."),
                    false,
                ));
                self.reload_targets();
            }
            Err(err) => self.compute.message = Some((err.to_string(), true)),
        }
    }
}
