//! The VPN a connection needs, e.g. a university VPN in front of its HPC cluster. It is part
//! of that connection's settings, so each connection can sit behind a different VPN:
//!
//! ```toml
//! [targets.hpc.vpn]
//! client = "globalprotect"            # globalprotect | networkmanager | interface
//! portal = "vpn.example.edu"
//! interface = "gpd0"                  # optional: the tunnel to look for
//! ```
//!
//! Assay checks it before every ssh call to that connection, so a closed VPN reads as
//! "connect the VPN" rather than a timeout. It never stores VPN credentials.

use std::process::{Command, Stdio};

use serde::Deserialize;

use super::targets::Target;
use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VpnClient {
    /// Palo Alto GlobalProtect (`globalprotect` CLI).
    GlobalProtect,
    /// A NetworkManager VPN or WireGuard connection (`nmcli`).
    NetworkManager,
    /// Any VPN: connected when its tunnel interface is up.
    #[default]
    Interface,
}

impl VpnClient {
    pub const ALL: [VpnClient; 3] = [
        VpnClient::GlobalProtect,
        VpnClient::NetworkManager,
        VpnClient::Interface,
    ];

    pub fn name(self) -> &'static str {
        match self {
            VpnClient::GlobalProtect => "globalprotect",
            VpnClient::NetworkManager => "networkmanager",
            VpnClient::Interface => "interface",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VpnClient::GlobalProtect => "GlobalProtect",
            VpnClient::NetworkManager => "NetworkManager",
            VpnClient::Interface => "Network interface",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Vpn {
    #[serde(default)]
    pub client: VpnClient,
    /// GlobalProtect portal.
    #[serde(default)]
    pub portal: Option<String>,
    /// NetworkManager connection name.
    #[serde(default)]
    pub connection: Option<String>,
    /// Tunnel interface, e.g. `gpd0`, `tun0`, `wg0`.
    #[serde(default)]
    pub interface: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VpnState {
    Connected {
        via: String,
    },
    /// The VPN is not connected, but the target host answers directly on this network
    /// (e.g. on campus where the VPN is not required).
    Direct,
    /// The client is connected, but to another network's gateway.
    Elsewhere {
        gateway: String,
    },
    Disconnected,
}

impl VpnState {
    /// Whether the target can be reached without connecting the VPN first.
    pub fn allows_connection(&self) -> bool {
        matches!(self, VpnState::Connected { .. } | VpnState::Direct)
    }
}

impl Vpn {
    /// Whether `target` can be reached through this VPN, or directly on the current
    /// network (for example, on campus where no VPN is needed).
    pub fn state_for(&self, target: &Target) -> VpnState {
        let state = self.state();
        if !matches!(state, VpnState::Connected { .. }) && host_answers(target) {
            return VpnState::Direct;
        }
        state
    }

    /// Whether this VPN is up. GlobalProtect connects to one gateway at a time, so it only
    /// counts when its gateway is this connection's portal (or a gateway on the same site).
    pub fn state(&self) -> VpnState {
        let by_client = match self.client {
            VpnClient::GlobalProtect => {
                globalprotect_gateway().map(|gateway| self.globalprotect_state(gateway))
            }
            VpnClient::NetworkManager => self
                .connection
                .as_deref()
                .and_then(networkmanager_active)
                .map(|up| {
                    if up {
                        VpnState::Connected {
                            via: self.client.label().to_string(),
                        }
                    } else {
                        VpnState::Disconnected
                    }
                }),
            VpnClient::Interface => None,
        };
        self.state_from(by_client)
    }

    /// Combine what the VPN client said (`None`: it did not say) with the tunnel interface.
    fn state_from(&self, by_client: Option<VpnState>) -> VpnState {
        let tunnel = self.interface.as_deref().filter(|name| interface_up(name));
        match (by_client, tunnel) {
            (Some(state), _) => state,
            (None, Some(name)) => VpnState::Connected {
                via: name.to_string(),
            },
            (None, None) => VpnState::Disconnected,
        }
    }

    fn globalprotect_state(&self, gateway: Option<String>) -> VpnState {
        let Some(gateway) = gateway else {
            return VpnState::Disconnected;
        };
        let ours = self
            .portal
            .as_deref()
            .is_none_or(|portal| same_site(portal, &gateway));
        if ours {
            VpnState::Connected {
                via: format!("GlobalProtect · {gateway}"),
            }
        } else {
            VpnState::Elsewhere { gateway }
        }
    }

    pub fn is_up(&self) -> bool {
        matches!(self.state(), VpnState::Connected { .. })
    }

    /// The command that connects it, to run here or to copy into a terminal.
    pub fn connect_command(&self) -> Option<Vec<String>> {
        match self.client {
            VpnClient::GlobalProtect => {
                let portal = self.portal.clone()?;
                Some(vec![
                    "globalprotect".into(),
                    "connect".into(),
                    "--portal".into(),
                    portal,
                ])
            }
            VpnClient::NetworkManager => Some(vec![
                "nmcli".into(),
                "connection".into(),
                "up".into(),
                self.connection.clone()?,
            ]),
            VpnClient::Interface => None,
        }
    }

    /// Run the connect command. Clients that need a password or a browser sign-in may
    /// refuse without a terminal; the error then says to run the command in one.
    pub fn connect(&self) -> Result<String> {
        let command = self.connect_command().ok_or_else(|| {
            Error::Config(
                "this VPN has no connect command; connect it with its own app".to_string(),
            )
        })?;
        let output = Command::new(&command[0])
            .args(&command[1..])
            .stdin(Stdio::null())
            .output()
            .map_err(Error::io(&command[0]))?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if output.status.success() && self.is_up() {
            return Ok(text);
        }
        Err(Error::Config(format!(
            "the VPN did not connect from Assay ({}); run `{}` in a terminal",
            String::from_utf8_lossy(&output.stderr).trim(),
            command.join(" ")
        )))
    }
}

/// `globalprotect show --details`: `None` when the CLI is missing, `Some(None)` when it is
/// not connected, else the gateway it is connected to.
fn globalprotect_gateway() -> Option<Option<String>> {
    let output = Command::new("globalprotect")
        .args(["show", "--details"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    globalprotect_report(&String::from_utf8_lossy(&output.stdout))
}

/// What `globalprotect show --details` says: `Some(Some(gateway))` when connected,
/// `Some(None)` when it says it is disconnected, `None` when it says neither. The CLI
/// refuses to answer while another GlobalProtect CLI session is open ("Unable to establish
/// a new GlobalProtect connection…"); that must not read as "disconnected".
fn globalprotect_report(details: &str) -> Option<Option<String>> {
    if let Some(gateway) = gateway_name(details) {
        return Some(Some(gateway));
    }
    let lower = details.to_lowercase();
    let disconnected = lower.contains("status: disconnected") || lower.contains("not connected");
    disconnected.then_some(None)
}

fn gateway_name(details: &str) -> Option<String> {
    details
        .lines()
        .find_map(|line| line.trim().strip_prefix("Gateway Name:"))
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// `vpn.uni.edu` and `gw2.uni.edu` are the same site: their last two labels match.
fn same_site(portal: &str, gateway: &str) -> bool {
    let site = |host: &str| -> Vec<String> {
        host.trim()
            .to_lowercase()
            .rsplit('.')
            .take(2)
            .map(str::to_string)
            .collect()
    };
    site(portal) == site(gateway)
}

fn networkmanager_active(connection: &str) -> Option<bool> {
    let output = Command::new("nmcli")
        .args(["-t", "-f", "NAME", "connection", "show", "--active"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line == connection),
    )
}

/// A tunnel is up when its interface exists and is not down (tunnels report `unknown`).
fn interface_up(name: &str) -> bool {
    let state =
        std::fs::read_to_string(format!("/sys/class/net/{name}/operstate")).unwrap_or_default();
    !state.is_empty() && state.trim() != "down"
}

/// Refuse to reach `target` while the VPN it needs is down, saying how to connect it.
pub fn require(name: &str, target: &Target) -> Result<()> {
    let Some(vpn) = &target.vpn else {
        return Ok(());
    };
    let how = vpn
        .connect_command()
        .map_or("with its app".to_string(), |command| {
            format!("with `{}`", command.join(" "))
        });
    // The VPN is only a means to reach the host: when the host answers directly, never refuse.
    match vpn.state_for(target) {
        VpnState::Connected { .. } | VpnState::Direct => Ok(()),
        VpnState::Elsewhere { gateway } => Err(Error::Config(format!(
            "{name} needs its VPN, but {} is connected to {gateway}; connect it {how}",
            vpn.client.label()
        ))),
        VpnState::Disconnected => Err(Error::Config(format!(
            "{name} needs its VPN, which is not connected; connect it {how}"
        ))),
    }
}

/// Whether the target's ssh port accepts a connection within a couple of seconds. Hosts
/// given as `~/.ssh/config` aliases that do not resolve count as not answering.
fn host_answers(target: &Target) -> bool {
    let Some(login) = target.host.as_deref() else {
        return false;
    };
    let machine = login.rsplit('@').next().unwrap_or(login);
    port_answers(machine, 22)
}

fn port_answers(machine: &str, port: u16) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    let Ok(mut addresses) = (machine, port).to_socket_addrs() else {
        return false;
    };
    addresses.any(|address| {
        TcpStream::connect_timeout(&address, std::time::Duration::from_secs(2)).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs::targets;

    #[test]
    fn each_target_carries_its_own_vpn() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.toml");
        let text = "[targets.hpc]\nkind = \"slurm\"\nhost = \"me@hpc\"\nqos = \"stud\"\n\n[targets.hpc.vpn]\nclient = \"globalprotect\"\nportal = \"vpn.example.edu\"\n\n[targets.lab]\nkind = \"ssh\"\nhost = \"me@lab\"\n";
        std::fs::write(&path, text).unwrap();
        let all = targets::load(Some(&path)).unwrap();
        let vpn = all["hpc"].vpn.as_ref().unwrap();
        assert_eq!(vpn.client, VpnClient::GlobalProtect);
        assert_eq!(
            vpn.connect_command().unwrap().join(" "),
            "globalprotect connect --portal vpn.example.edu"
        );
        assert_eq!(all["hpc"].qos.as_deref(), Some("stud"));
        assert!(all["lab"].vpn.is_none());
        assert!(require("lab", &all["lab"]).is_ok());
    }

    #[test]
    fn globalprotect_counts_only_for_its_own_site() {
        let details =
            "   Gateway Name: vpn.example.edu\nGateway Description: VPN-Students\n";
        assert_eq!(
            gateway_name(details).as_deref(),
            Some("vpn.example.edu")
        );
        assert_eq!(gateway_name("GlobalProtect status: Disconnected"), None);
        assert_eq!(
            globalprotect_report("GlobalProtect status: Disconnected"),
            Some(None)
        );
        let vpn = Vpn {
            client: VpnClient::GlobalProtect,
            portal: Some("vpn.example.edu".into()),
            ..Vpn::default()
        };
        assert!(matches!(
            vpn.globalprotect_state(Some("gw.example.edu".into())),
            VpnState::Connected { .. }
        ));
        assert!(matches!(
            vpn.globalprotect_state(Some("vpn.other.edu".into())),
            VpnState::Elsewhere { .. }
        ));
        assert_eq!(vpn.globalprotect_state(None), VpnState::Disconnected);
    }

    #[test]
    fn a_tunnel_that_does_not_exist_is_not_up() {
        let vpn = Vpn {
            interface: Some("rlab-test-no-such-tun".into()),
            ..Vpn::default()
        };
        assert_eq!(vpn.state(), VpnState::Disconnected);
        assert!(interface_up("lo"));
    }

    #[test]
    fn a_setting_with_a_line_break_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.toml");
        std::fs::write(
            &path,
            "[targets.hpc]\nkind = \"slurm\"\npartition = \"stud\\n#SBATCH --qos=stud\"\n",
        )
        .unwrap();
        let err = targets::read_file(&path).unwrap_err().to_string();
        assert!(err.contains("`partition` must be one line"), "{err}");
    }

    #[test]
    fn a_busy_globalprotect_cli_is_not_read_as_disconnected() {
        let busy = "Unable to establish a new GlobalProtect connection as a GlobalProtect connection is already established from this Linux system by the same user or another user.";
        assert_eq!(globalprotect_report(busy), None);
        let vpn = Vpn {
            client: VpnClient::GlobalProtect,
            interface: Some("lo".into()),
            ..Vpn::default()
        };
        // With the CLI unsure, the tunnel interface decides (`lo` is always up).
        assert!(matches!(vpn.state_from(None), VpnState::Connected { .. }));
    }

    #[test]
    fn direct_reachability_allows_connection_without_vpn() {
        assert!(VpnState::Direct.allows_connection());
        assert!(!VpnState::Disconnected.allows_connection());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(port_answers("127.0.0.1", port));
        drop(listener);
        assert!(!port_answers("127.0.0.1", port));
    }
}

#[cfg(test)]
mod live {
    /// `cargo test -p rlab-core vpn_allows_reachable_targets -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn vpn_allows_reachable_targets() {
        let path = crate::runs::targets::targets_path();
        let targets = crate::runs::targets::load(path.as_deref()).unwrap();
        for (name, target) in targets.iter().filter(|(_, target)| target.vpn.is_some()) {
            let vpn = target.vpn.as_ref().unwrap();
            println!(
                "{name}: state {:?}, require {:?}",
                vpn.state(),
                super::require(name, target)
            );
        }
    }
}
