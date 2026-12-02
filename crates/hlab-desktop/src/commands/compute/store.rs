//! What the Compute tab has read so far, kept between visits to the tab. Every read is slow
//! (ssh, VPN clients, the kaggle CLI, the Hugging Face API), so it runs on a blocking task
//! and its outcome lands here; the screen only ever reads this store. Nothing is read again
//! until the researcher asks (Refresh, Check again) or the target's settings change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hlab_core::compute::hubs::{HuggingFace, Kaggle};
use hlab_core::compute::{local, slurm};
use hlab_core::runs::targets::Target;
use hlab_core::runs::vpn::{Vpn, VpnState};

use super::catalog::Item;
use super::words::{now, say};

pub use super::plan::{due, refresh};

/// One background read.
#[derive(Debug, Clone)]
pub enum Load<T> {
    /// Being read; the last reading, if any, stays on screen meanwhile.
    Reading {
        last: Option<(T, f64)>,
    },
    Ready {
        value: T,
        at: f64,
    },
    Failed {
        error: String,
        at: f64,
    },
    /// Not attempted: the connection's VPN is down, so ssh would only time out.
    NeedsVpn {
        at: f64,
    },
}

impl<T> Load<T> {
    pub(super) fn from(result: hlab_core::Result<T>) -> Load<T> {
        match result {
            Ok(value) => Load::Ready { value, at: now() },
            Err(err) => Load::Failed {
                error: say(&err),
                at: now(),
            },
        }
    }

    /// A read whose task ended without an outcome.
    fn stopped() -> Load<T> {
        Load::Failed {
            error: "The read stopped unexpectedly. Try again.".to_string(),
            at: now(),
        }
    }

    pub fn is_reading(&self) -> bool {
        matches!(self, Load::Reading { .. })
    }

    /// Reading again, keeping `previous`'s value to show until the new one lands.
    fn again(previous: Option<Load<T>>) -> Load<T> {
        let last = match previous {
            Some(Load::Ready { value, at }) => Some((value, at)),
            Some(Load::Reading { last }) => last,
            Some(Load::Failed { .. } | Load::NeedsVpn { .. }) | None => None,
        };
        Load::Reading { last }
    }
}

/// What reading a target gives: a cluster's snapshot, or the name an SSH server answers to.
#[derive(Debug, Clone)]
pub enum TargetRead {
    Cluster(Box<slurm::Snapshot>),
    Server { hostname: String },
}

/// A target's read, with the settings it was read with: once they change it is stale.
#[derive(Debug, Clone)]
pub struct TargetEntry {
    pub read_with: Target,
    pub load: Load<TargetRead>,
}

#[derive(Debug, Clone)]
pub enum VpnLoad {
    Checking,
    Connecting,
    Known { state: VpnState, at: f64 },
}

#[derive(Debug, Clone)]
pub struct VpnEntry {
    pub read_with: Vpn,
    pub load: VpnLoad,
}

#[derive(Debug, Default)]
pub struct Reads {
    root: Option<PathBuf>,
    /// The tab has asked for its selection, so what it shows is read without a click. Until
    /// then the overview fetched as the tab appears must not read the first target ahead of
    /// the one the tab remembers.
    pub opened: bool,
    pub selected: Option<Item>,
    targets: BTreeMap<String, TargetEntry>,
    vpns: BTreeMap<String, VpnEntry>,
    pub local: Option<Load<local::Snapshot>>,
    pub kaggle: Option<Load<Kaggle>>,
    pub hugging_face: Option<Load<Option<HuggingFace>>>,
}

impl Reads {
    /// Forget everything read for another project.
    pub fn use_root(&mut self, root: &Path) {
        if self.root.as_deref() != Some(root) {
            *self = Reads {
                root: Some(root.to_path_buf()),
                opened: self.opened,
                ..Reads::default()
            };
        }
    }

    /// `name`'s read, unless its settings changed since.
    pub fn target(&self, name: &str, current: &Target) -> Option<&Load<TargetRead>> {
        self.targets
            .get(name)
            .filter(|entry| entry.read_with == *current)
            .map(|entry| &entry.load)
    }

    pub fn vpn(&self, name: &str, current: &Vpn) -> Option<&VpnLoad> {
        self.vpns
            .get(name)
            .filter(|entry| entry.read_with == *current)
            .map(|entry| &entry.load)
    }

    pub fn set_vpn(&mut self, name: &str, vpn: &Vpn, load: VpnLoad) {
        let entry = VpnEntry {
            read_with: vpn.clone(),
            load,
        };
        self.vpns.insert(name.to_string(), entry);
    }

    /// Stop showing `name`'s VPN as connecting while its client is still at it, so it is
    /// checked again and Check again works.
    pub fn stop_waiting_for_vpn(&mut self, name: &str) {
        let connecting = self
            .vpns
            .get(name)
            .is_some_and(|entry| matches!(entry.load, VpnLoad::Connecting));
        if connecting {
            self.vpns.remove(name);
        }
    }

    /// Drop a target's reads, e.g. once it is removed or a job of it was cancelled.
    pub fn forget(&mut self, name: &str) {
        self.targets.remove(name);
    }

    fn busy(&self, job: &ReadJob) -> bool {
        match job {
            ReadJob::Target { name, .. } => self
                .targets
                .get(name)
                .is_some_and(|entry| entry.load.is_reading()),
            ReadJob::Vpn { name, .. } => self
                .vpns
                .get(name)
                .is_some_and(|entry| matches!(entry.load, VpnLoad::Checking | VpnLoad::Connecting)),
            ReadJob::Local { .. } => self.local.as_ref().is_some_and(Load::is_reading),
            ReadJob::Kaggle => self.kaggle.as_ref().is_some_and(Load::is_reading),
            ReadJob::HuggingFace => self.hugging_face.as_ref().is_some_and(Load::is_reading),
        }
    }

    /// Mark `job` as running; `false` when the same read is already running.
    pub fn begin(&mut self, job: &ReadJob) -> bool {
        if self.busy(job) {
            return false;
        }
        match job {
            ReadJob::Target { name, target } => {
                let previous = self
                    .targets
                    .remove(name)
                    .filter(|entry| entry.read_with == **target)
                    .map(|entry| entry.load);
                let entry = TargetEntry {
                    read_with: target.as_ref().clone(),
                    load: Load::again(previous),
                };
                self.targets.insert(name.clone(), entry);
                if let Some(vpn) = &target.vpn {
                    self.set_vpn(name, vpn, VpnLoad::Checking);
                }
            }
            ReadJob::Vpn { name, vpn, .. } => self.set_vpn(name, vpn, VpnLoad::Checking),
            ReadJob::Local { .. } => self.local = Some(Load::again(self.local.take())),
            ReadJob::Kaggle => self.kaggle = Some(Load::again(self.kaggle.take())),
            ReadJob::HuggingFace => {
                self.hugging_face = Some(Load::again(self.hugging_face.take()));
            }
        }
        true
    }

    /// A read whose task stopped without an outcome shows as failed, so it is not started
    /// again on its own (it would likely stop again) and Try again is offered.
    pub fn abandon(&mut self, job: &ReadJob) {
        match job {
            ReadJob::Target { name, target } => {
                let entry = TargetEntry {
                    read_with: target.as_ref().clone(),
                    load: Load::stopped(),
                };
                self.targets.insert(name.clone(), entry);
                self.vpns.remove(name);
            }
            ReadJob::Vpn { name, .. } => {
                self.vpns.remove(name);
            }
            ReadJob::Local { .. } => self.local = Some(Load::stopped()),
            ReadJob::Kaggle => self.kaggle = Some(Load::stopped()),
            ReadJob::HuggingFace => self.hugging_face = Some(Load::stopped()),
        }
    }

    /// Store `outcome`; returns the reads it makes due. A VPN found connected (say, after
    /// the researcher connected it in its own app and pressed Check again) is due to read
    /// every target that was waiting for it.
    pub fn finish(&mut self, outcome: Outcome) -> Vec<ReadJob> {
        match outcome {
            Outcome::Target {
                name,
                target,
                vpn,
                load,
            } => {
                if let (Some(state), Some(config)) = (vpn, &target.vpn) {
                    let at = now();
                    self.set_vpn(&name, config, VpnLoad::Known { state, at });
                }
                let entry = TargetEntry {
                    read_with: *target,
                    load,
                };
                self.targets.insert(name, entry);
            }
            Outcome::Vpn { name, vpn, state } => {
                let up = state.allows_connection();
                let at = now();
                self.set_vpn(&name, &vpn, VpnLoad::Known { state, at });
                if up {
                    return self.waiting_for(&vpn);
                }
            }
            Outcome::Local(load) => self.local = Some(load),
            Outcome::Kaggle(load) => self.kaggle = Some(load),
            Outcome::HuggingFace(load) => self.hugging_face = Some(load),
        }
        Vec::new()
    }

    /// The targets behind `vpn` that were not read because it was down.
    fn waiting_for(&self, vpn: &Vpn) -> Vec<ReadJob> {
        self.targets
            .iter()
            .filter(|(_, entry)| {
                matches!(entry.load, Load::NeedsVpn { .. })
                    && entry.read_with.vpn.as_ref() == Some(vpn)
            })
            .map(|(name, entry)| ReadJob::Target {
                name: name.clone(),
                target: Box::new(entry.read_with.clone()),
            })
            .collect()
    }
}

/// A read to run on a blocking task.
#[derive(Debug, Clone)]
pub enum ReadJob {
    /// The target's VPN, then the cluster (Slurm) or a reachability check (SSH).
    Target {
        name: String,
        target: Box<Target>,
    },
    Vpn {
        name: String,
        target: Box<Target>,
        vpn: Vpn,
    },
    Local {
        root: PathBuf,
    },
    Kaggle,
    HuggingFace,
}

#[derive(Debug)]
pub enum Outcome {
    Target {
        name: String,
        target: Box<Target>,
        vpn: Option<VpnState>,
        load: Load<TargetRead>,
    },
    Vpn {
        name: String,
        vpn: Vpn,
        state: VpnState,
    },
    Local(Load<local::Snapshot>),
    Kaggle(Load<Kaggle>),
    HuggingFace(Load<Option<HuggingFace>>),
}

/// The Tauri-managed home of [`Reads`].
#[derive(Debug, Default)]
pub struct Store(Mutex<Reads>);

impl Store {
    pub fn lock(&self) -> MutexGuard<'_, Reads> {
        // A panic while holding the lock leaves plain data behind; it is still readable.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
