//! The VPN of one connection: whether it is up (checked in the background), connecting it
//! from rlab or copying the command, and its fields in the connection's form. A VPN belongs
//! to a connection, not to this computer, so different connections can use different VPNs.

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::runs::targets::{self, Target};
use rlab_core::runs::vpn::{Vpn, VpnClient, VpnState};

use super::Load;
use crate::Studio;

/// Where a connection is saved.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// `~/.config/rlab/targets.toml`, for every project on this computer.
    Everywhere,
    /// The project's `research/targets.toml`, committed with it.
    Project,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Scope::Everywhere => "All my projects",
            Scope::Project => "This project only",
        }
    }
}

/// The VPN fields of the connection form: (label, placeholder, shown for).
const FIELDS: [(&str, &str, Option<VpnClient>); 3] = [
    (
        "Portal",
        "vpnstudents.unibocconi.it",
        Some(VpnClient::GlobalProtect),
    ),
    (
        "NetworkManager connection",
        "University VPN",
        Some(VpnClient::NetworkManager),
    ),
    ("Tunnel interface (optional)", "gpd0, tun0 or wg0", None),
];

pub struct VpnFields {
    pub client: Option<VpnClient>,
    inputs: Vec<Entity<InputState>>,
}

impl VpnFields {
    pub fn new(vpn: Option<&Vpn>, window: &mut Window, cx: &mut App) -> VpnFields {
        let values = [
            vpn.and_then(|vpn| vpn.portal.clone()),
            vpn.and_then(|vpn| vpn.connection.clone()),
            vpn.and_then(|vpn| vpn.interface.clone()),
        ];
        let inputs = FIELDS
            .iter()
            .zip(values)
            .map(|((_, placeholder, _), current)| {
                cx.new(|cx| {
                    let mut state = InputState::new(window, cx).placeholder(*placeholder);
                    state.set_value(current.unwrap_or_default(), window, cx);
                    state
                })
            })
            .collect();
        VpnFields {
            client: vpn.map(|vpn| vpn.client),
            inputs,
        }
    }

    pub fn vpn(&self, cx: &App) -> Option<Vpn> {
        let client = self.client?;
        let text = |index: usize| {
            let value = self.inputs[index].read(cx).value().trim().to_string();
            Some(value).filter(|value| !value.is_empty())
        };
        Some(Vpn {
            client,
            portal: text(0),
            connection: text(1),
            interface: text(2),
        })
    }
}

impl Studio {
    pub(super) fn scope_path(&self, scope: Scope) -> Option<std::path::PathBuf> {
        match scope {
            Scope::Everywhere => targets::targets_path(),
            Scope::Project => Some(targets::project_targets_path(&self.workspace.root)),
        }
    }

    pub(super) fn scope_of(&self, name: &str) -> Scope {
        if self.compute.in_project.contains(name) {
            Scope::Project
        } else {
            Scope::Everywhere
        }
    }

    /// Check the VPN of every connection that has one, in the background.
    pub(super) fn refresh_vpns(&mut self, cx: &mut Context<Self>) {
        let Some(Ok(all)) = &self.compute.targets else {
            return;
        };
        let with_vpn: Vec<(String, Vpn)> = all
            .iter()
            .filter_map(|(name, target)| Some((name.clone(), target.vpn.clone()?)))
            .collect();
        self.compute
            .vpn_states
            .retain(|name, _| with_vpn.iter().any(|(other, _)| other == name));
        for (name, vpn) in with_vpn {
            self.compute.vpn_states.insert(name.clone(), Load::Loading);
            self.in_background(
                cx,
                move || Ok(vpn.state()),
                move |panel, load| {
                    panel.vpn_states.insert(name, load);
                },
            );
        }
    }

    /// "VPN not connected" for the list, when the connection's VPN is known to be down.
    pub(super) fn vpn_problem(&self, name: &str) -> Option<String> {
        match self.compute.vpn_states.get(name)? {
            Load::Ready(VpnState::Disconnected, _) => Some("VPN not connected".to_string()),
            Load::Ready(VpnState::Elsewhere { gateway }, _) => Some(format!("VPN on {gateway}")),
            _ => None,
        }
    }

    /// The VPN line in a connection's detail: status, Connect and Copy command.
    pub(super) fn vpn_strip(
        &self,
        name: &str,
        target: &Target,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let vpn = target.vpn.as_ref()?;
        let theme = cx.theme().clone();
        let state = self.compute.vpn_states.get(name);
        let (status, color) = match state {
            Some(Load::Ready(VpnState::Connected { via }, _)) => {
                (format!("VPN connected · {via}"), theme.success)
            }
            Some(Load::Ready(VpnState::Elsewhere { gateway }, _)) => (
                format!(
                    "{} is connected to {gateway}, not this connection's VPN",
                    vpn.client.label()
                ),
                theme.warning,
            ),
            Some(Load::Ready(VpnState::Disconnected, _)) => (
                format!(
                    "Needs its {} VPN, which is not connected",
                    vpn.client.label()
                ),
                theme.warning,
            ),
            Some(Load::Failed(err)) => (err.clone(), theme.danger),
            _ => ("Checking the VPN…".to_string(), theme.muted_foreground),
        };
        let up = matches!(state, Some(Load::Ready(VpnState::Connected { .. }, _)));
        let mut row = div()
            .h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(color.opacity(0.5))
            .bg(color.opacity(0.08))
            .child(div().size(px(8.)).rounded_full().bg(color))
            .child(div().text_sm().text_color(color).child(status))
            .child(div().flex_1());
        if let Some(command) = vpn.connect_command() {
            if !up {
                let key = name.to_string();
                row = row.child(
                    Button::new("vpn-connect")
                        .primary()
                        .small()
                        .label("Connect VPN")
                        .on_click(cx.listener(move |studio, _, _, cx| {
                            studio.connect_vpn(&key, cx);
                            cx.notify();
                        })),
                );
            }
            let line = command.join(" ");
            row = row.child(
                Button::new("vpn-copy")
                    .ghost()
                    .small()
                    .label("Copy command")
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(line.clone()))
                    }),
            );
        }
        let key = name.to_string();
        Some(
            row.child(
                Button::new("vpn-recheck")
                    .ghost()
                    .small()
                    .label("Check again")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.recheck_vpn(&key, cx);
                        cx.notify();
                    })),
            ),
        )
    }

    pub(super) fn recheck_vpn(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(vpn) = self.target(name).and_then(|target| target.vpn.clone()) else {
            return;
        };
        self.compute
            .vpn_states
            .insert(name.to_string(), Load::Loading);
        let key = name.to_string();
        self.in_background(
            cx,
            move || Ok(vpn.state()),
            move |panel, load| {
                panel.vpn_states.insert(key, load);
            },
        );
    }

    fn connect_vpn(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(vpn) = self.target(name).and_then(|target| target.vpn.clone()) else {
            return;
        };
        self.compute
            .vpn_states
            .insert(name.to_string(), Load::Loading);
        self.compute.message = Some((format!("Connecting {name}'s VPN…"), false));
        let key = name.to_string();
        self.in_background(
            cx,
            move || vpn.connect().map(|_| vpn.state()),
            move |panel, load| {
                panel.message = match &load {
                    Load::Failed(err) => Some((err.clone(), true)),
                    _ => Some((
                        "VPN connected. Press Refresh to read the cluster.".to_string(),
                        false,
                    )),
                };
                panel.slurm.remove(&key);
                panel.vpn_states.insert(key, load);
            },
        );
    }

    /// The VPN part of the connection form.
    pub(super) fn vpn_form_fields(&self, fields: &VpnFields, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let mut clients = div().h_flex().flex_wrap().gap_2();
        let choices = [
            None,
            Some(VpnClient::GlobalProtect),
            Some(VpnClient::NetworkManager),
            Some(VpnClient::Interface),
        ];
        for client in choices {
            let label = client.map_or("No VPN", VpnClient::label);
            let id = client.map_or("none", VpnClient::name);
            let button = Button::new(SharedString::from(format!("form-vpn-{id}")))
                .small()
                .label(label)
                .on_click(cx.listener(move |studio, _, _, cx| {
                    if let Some(form) = studio.compute.form.as_mut() {
                        form.vpn.client = client;
                    }
                    cx.notify();
                }));
            clients = clients.child(if fields.client == client {
                button.primary()
            } else {
                button
            });
        }
        let mut section = div()
            .v_flex()
            .gap_2()
            .child(div().text_sm().font_semibold().child("VPN"))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("The VPN this connection needs. rlab checks it before reaching the host; it never stores VPN passwords."),
            )
            .child(clients);
        let Some(client) = fields.client else {
            return section;
        };
        for ((label, _, shown_for), input) in FIELDS.iter().zip(&fields.inputs) {
            if shown_for.is_some_and(|only| only != client) {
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
    }

    /// "Save for: All my projects | This project only".
    pub(super) fn scope_buttons(&self, current: Scope, cx: &mut Context<Self>) -> Div {
        let mut row = div().h_flex().gap_2().items_center().child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Save for"),
        );
        for scope in [Scope::Everywhere, Scope::Project] {
            let button = Button::new(SharedString::from(format!("form-scope-{}", scope.label())))
                .small()
                .label(scope.label())
                .on_click(cx.listener(move |studio, _, _, cx| {
                    if let Some(form) = studio.compute.form.as_mut() {
                        form.scope = scope;
                    }
                    cx.notify();
                }));
            row = row.child(if scope == current {
                button.primary()
            } else {
                button
            });
        }
        row
    }
}
