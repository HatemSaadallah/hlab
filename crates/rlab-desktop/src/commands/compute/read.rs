//! Running one background read: the slow part, on a blocking task, away from the store.

use rlab_core::compute::{self, local, slurm};
use rlab_core::runs::targets::Target;
use rlab_core::runs::vpn::{Vpn, VpnState};
use rlab_core::types::TargetKind;

use super::store::{Load, Outcome, ReadJob, TargetRead};
use super::words::now;

impl ReadJob {
    /// Do the read. Blocks on processes and the network.
    pub fn run(self) -> Outcome {
        match self {
            ReadJob::Target { name, target } => read_target(name, target),
            ReadJob::Vpn { name, vpn } => {
                let state = vpn.state();
                Outcome::Vpn { name, vpn, state }
            }
            ReadJob::Local { root } => Outcome::Local(Load::from(local::snapshot(&root))),
            ReadJob::Kaggle => Outcome::Kaggle(Load::from(compute::hubs::kaggle_account())),
            ReadJob::HuggingFace => Outcome::HuggingFace(Load::from(compute::hubs::hugging_face())),
        }
    }
}

/// A closed VPN stops the read before ssh, so it reads as "connect the VPN".
fn read_target(name: String, target: Box<Target>) -> Outcome {
    let vpn = target.vpn.as_ref().map(Vpn::state);
    let vpn_closed = vpn
        .as_ref()
        .is_some_and(|state| !matches!(state, VpnState::Connected { .. }));
    let load = if vpn_closed {
        Load::NeedsVpn { at: now() }
    } else {
        Load::from(reach(&name, &target))
    };
    Outcome::Target {
        name,
        target,
        vpn,
        load,
    }
}

fn reach(name: &str, target: &Target) -> rlab_core::Result<TargetRead> {
    match target.kind {
        TargetKind::Slurm => {
            slurm::snapshot(target, name).map(|snapshot| TargetRead::Cluster(Box::new(snapshot)))
        }
        // Hugging Face is read on its own page, from its web API.
        TargetKind::Hf => Ok(TargetRead::Server {
            hostname: "Hugging Face Jobs".to_string(),
        }),
        TargetKind::Ssh | TargetKind::Local => {
            let hostname = compute::ssh(target.host(name)?, "hostname")?;
            let hostname = hostname.trim().to_string();
            Ok(TargetRead::Server { hostname })
        }
    }
}
