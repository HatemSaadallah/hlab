//! One connection's VPN as the detail shows it. A VPN belongs to its connection, not to
//! this computer, so each target says whether *its* VPN is up, and a closed one reads as
//! "connect the VPN", never as an ssh timeout.

use rlab_core::runs::vpn::{Vpn, VpnState};
use serde::Serialize;

use super::store::VpnLoad;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum VpnStatus {
    NotChecked,
    Checking,
    Connecting,
    Connected,
    Direct,
    Elsewhere,
    Disconnected,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct VpnView {
    /// "GlobalProtect", "NetworkManager", "Network interface".
    pub client: String,
    pub status: VpnStatus,
    pub headline: String,
    pub detail: Option<String>,
    /// The command line that connects it, to run here or copy into a terminal.
    pub connect_command: Option<String>,
    pub can_connect: bool,
    pub checked_at: Option<f64>,
}

pub fn view(name: &str, vpn: &Vpn, load: Option<&VpnLoad>) -> VpnView {
    let client = vpn.client.label();
    let connect_command = vpn.connect_command().map(|command| command.join(" "));
    let how = match &connect_command {
        Some(_) => "Connect it here, or copy the command into a terminal.",
        None => "Connect it with its own app, then check again.",
    };
    let (status, headline, detail, checked_at) = match load {
        None => (
            VpnStatus::NotChecked,
            format!("{client} VPN not checked yet"),
            None,
            None,
        ),
        Some(VpnLoad::Checking) => (
            VpnStatus::Checking,
            "Checking the VPN…".to_string(),
            None,
            None,
        ),
        Some(VpnLoad::Connecting) => (
            VpnStatus::Connecting,
            format!("Connecting {name}'s VPN…"),
            Some(format!("{client} may ask you to sign in.")),
            None,
        ),
        Some(VpnLoad::Known { state, at }) => {
            let (status, headline, detail) = known(name, client, state, how);
            (status, headline, detail, Some(*at))
        }
    };
    let can_connect = connect_command.is_some()
        && matches!(
            status,
            VpnStatus::NotChecked | VpnStatus::Disconnected | VpnStatus::Elsewhere
        );
    VpnView {
        client: client.to_string(),
        status,
        headline,
        detail,
        connect_command,
        can_connect,
        checked_at,
    }
}

fn known(
    name: &str,
    client: &str,
    state: &VpnState,
    how: &str,
) -> (VpnStatus, String, Option<String>) {
    match state {
        VpnState::Connected { via } => (
            VpnStatus::Connected,
            "VPN connected".to_string(),
            Some(via.clone()),
        ),
        VpnState::Direct => (
            VpnStatus::Direct,
            "Reachable on this network".to_string(),
            Some(format!(
                "Direct connection — {client} VPN is not needed here."
            )),
        ),
        VpnState::Elsewhere { gateway } => (
            VpnStatus::Elsewhere,
            format!("{client} is connected to {gateway}, not this connection's VPN"),
            Some(format!(
                "Assay will not reach {name} until its own VPN is connected. {how}"
            )),
        ),
        VpnState::Disconnected => (
            VpnStatus::Disconnected,
            format!("Needs its {client} VPN, which is not connected"),
            Some(format!(
                "Assay waits for the VPN instead of letting ssh to {name} time out. {how}"
            )),
        ),
    }
}

#[cfg(test)]
mod tests {
    use rlab_core::runs::vpn::VpnClient;

    use super::*;

    fn globalprotect() -> Vpn {
        Vpn {
            client: VpnClient::GlobalProtect,
            portal: Some("vpn.uni.edu".into()),
            ..Vpn::default()
        }
    }

    #[test]
    fn a_closed_vpn_asks_to_be_connected_and_offers_the_command() {
        let load = VpnLoad::Known {
            state: VpnState::Disconnected,
            at: 5.0,
        };
        let view = view("hpc", &globalprotect(), Some(&load));
        assert_eq!(view.status, VpnStatus::Disconnected);
        assert_eq!(
            view.headline,
            "Needs its GlobalProtect VPN, which is not connected"
        );
        assert!(view.can_connect);
        assert_eq!(
            view.connect_command.as_deref(),
            Some("globalprotect connect --portal vpn.uni.edu")
        );
        assert_eq!(view.checked_at, Some(5.0));
    }

    #[test]
    fn a_vpn_on_another_network_names_that_gateway() {
        let load = VpnLoad::Known {
            state: VpnState::Elsewhere {
                gateway: "vpn.other.edu".into(),
            },
            at: 0.0,
        };
        let view = view("hpc", &globalprotect(), Some(&load));
        assert!(view.headline.contains("connected to vpn.other.edu"));
        assert!(view.can_connect);
    }

    #[test]
    fn a_connected_vpn_says_how_and_cannot_be_connected_again() {
        let load = VpnLoad::Known {
            state: VpnState::Connected {
                via: "GlobalProtect · gw.uni.edu".into(),
            },
            at: 0.0,
        };
        let view = view("hpc", &globalprotect(), Some(&load));
        assert_eq!(view.status, VpnStatus::Connected);
        assert_eq!(view.detail.as_deref(), Some("GlobalProtect · gw.uni.edu"));
        assert!(!view.can_connect);
    }

    #[test]
    fn an_interface_vpn_has_no_connect_button() {
        let vpn = Vpn {
            interface: Some("tun0".into()),
            ..Vpn::default()
        };
        let load = VpnLoad::Known {
            state: VpnState::Disconnected,
            at: 0.0,
        };
        let view = view("box", &vpn, Some(&load));
        assert!(!view.can_connect);
        assert!(view.detail.unwrap().contains("its own app"));
    }

    #[test]
    fn a_directly_reachable_host_needs_no_vpn() {
        let load = VpnLoad::Known {
            state: VpnState::Direct,
            at: 10.0,
        };
        let view = view("hpc", &globalprotect(), Some(&load));
        assert_eq!(view.status, VpnStatus::Direct);
        assert_eq!(view.headline, "Reachable on this network");
        assert!(view.detail.unwrap().contains("GlobalProtect VPN is not needed"));
        assert!(!view.can_connect);
    }
}
