//! What the Compute tab has read so far, kept between visits to the tab. Every read is slow
//! (ssh, VPN clients, the kaggle CLI, the Hugging Face API), so it runs on a blocking task
//! and its outcome lands here; the screen only ever reads this store. Nothing is read again
//! until the researcher asks (Refresh, Check again) or the target's settings change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rlab_core::compute::hubs::{HuggingFace, Kaggle};
use rlab_core::compute::{self, local, slurm};
use rlab_core::runs::targets::Target;
use rlab_core::runs::vpn::{Vpn, VpnState};
use rlab_core::types::TargetKind;

use super::catalog::{Catalog, Item};
use super::words::{now, say};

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
    fn from(result: rlab_core::Result<T>) -> Load<T> {
        match result {
            Ok(value) => Load::Ready { value, at: now() },
            Err(err) => Load::Failed {
                error: say(&err),
                at: now(),
            },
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
            ReadJob::Vpn { name, vpn } => self.set_vpn(name, vpn, VpnLoad::Checking),
            ReadJob::Local { .. } => self.local = Some(Load::again(self.local.take())),
            ReadJob::Kaggle => self.kaggle = Some(Load::again(self.kaggle.take())),
            ReadJob::HuggingFace => {
                self.hugging_face = Some(Load::again(self.hugging_face.take()));
            }
        }
        true
    }

    /// Forget a read whose task stopped without an outcome, so it can be started again.
    pub fn abandon(&mut self, job: &ReadJob) {
        match job {
            ReadJob::Target { name, .. } => {
                self.targets.remove(name);
                self.vpns.remove(name);
            }
            ReadJob::Vpn { name, .. } => {
                self.vpns.remove(name);
            }
            ReadJob::Local { .. } => self.local = None,
            ReadJob::Kaggle => self.kaggle = None,
            ReadJob::HuggingFace => self.hugging_face = None,
        }
    }

    pub fn finish(&mut self, outcome: Outcome) {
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
                let at = now();
                self.set_vpn(&name, &vpn, VpnLoad::Known { state, at });
            }
            Outcome::Local(load) => self.local = Some(load),
            Outcome::Kaggle(load) => self.kaggle = Some(load),
            Outcome::HuggingFace(load) => self.hugging_face = Some(load),
        }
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
        TargetKind::Ssh | TargetKind::Local => {
            let hostname = compute::ssh(target.host(name)?, "hostname")?;
            let hostname = hostname.trim().to_string();
            Ok(TargetRead::Server { hostname })
        }
    }
}

/// What to start reading when `selected` is shown: its own read and those of the accounts
/// on the same cluster when they were never read, every VPN not checked yet, and this
/// computer (cheap, and the list shows its free disk).
pub fn missing(reads: &Reads, catalog: &Catalog, selected: &Item, root: &Path) -> Vec<ReadJob> {
    let mut jobs = Vec::new();
    if let Item::Target(name) = selected {
        let names = std::iter::once(name.clone()).chain(catalog.same_cluster(name));
        for name in names {
            let Some(target) = catalog.get(&name) else {
                continue;
            };
            if reads.target(&name, target).is_none() {
                jobs.push(ReadJob::Target {
                    name,
                    target: Box::new(target.clone()),
                });
            }
        }
    }
    for (name, target) in &catalog.targets {
        let queued = jobs
            .iter()
            .any(|job| matches!(job, ReadJob::Target { name: other, .. } if other == name));
        if let Some(vpn) = &target.vpn
            && !queued
            && reads.vpn(name, vpn).is_none()
        {
            jobs.push(ReadJob::Vpn {
                name: name.clone(),
                vpn: vpn.clone(),
            });
        }
    }
    let hub_missing = match selected {
        Item::Kaggle => reads.kaggle.is_none().then_some(ReadJob::Kaggle),
        Item::HuggingFace => reads.hugging_face.is_none().then_some(ReadJob::HuggingFace),
        Item::Local | Item::Target(_) => None,
    };
    jobs.extend(hub_missing);
    if reads.local.is_none() {
        jobs.push(ReadJob::Local {
            root: root.to_path_buf(),
        });
    }
    jobs
}

/// What Refresh reads again for `item`.
pub fn refresh(catalog: &Catalog, item: &Item, root: &Path) -> Vec<ReadJob> {
    match item {
        Item::Target(name) => catalog
            .get(name)
            .map(|target| ReadJob::Target {
                name: name.clone(),
                target: Box::new(target.clone()),
            })
            .into_iter()
            .collect(),
        Item::Local => vec![ReadJob::Local {
            root: root.to_path_buf(),
        }],
        Item::Kaggle => vec![ReadJob::Kaggle],
        Item::HuggingFace => vec![ReadJob::HuggingFace],
    }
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
