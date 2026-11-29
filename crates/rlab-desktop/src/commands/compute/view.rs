//! The Compute tab as one view model: the list on the left with a one-line status each,
//! and the detail of the selected item.

use rlab_core::runs::targets::Target;
use rlab_core::runs::vpn::VpnState;
use rlab_core::types::TargetKind;
use serde::Serialize;

use super::catalog::{self, Catalog, Files, Item, Scope};
use super::cluster::{self, ClusterView, SiblingView};
use super::hubs::{self, HuggingFaceDetail, KaggleDetail, LocalDetail};
use super::store::{Load, Reads, TargetRead, VpnLoad};
use super::vpn::{self, VpnView};
use super::words::size_words;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Neutral,
    Busy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ReadState {
    NotRead,
    Reading,
    Ready,
    Failed,
    NeedsVpn,
}

/// Where a background read stands, and when it last finished.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReadInfo {
    pub state: ReadState,
    pub checked_at: Option<f64>,
    pub error: Option<String>,
}

impl ReadInfo {
    pub fn of<T>(load: Option<&Load<T>>) -> (ReadInfo, Option<&T>) {
        let info = |state, checked_at, error| ReadInfo {
            state,
            checked_at,
            error,
        };
        match load {
            None => (info(ReadState::NotRead, None, None), None),
            Some(Load::Reading { last: None }) => (info(ReadState::Reading, None, None), None),
            Some(Load::Reading {
                last: Some((value, at)),
            }) => (info(ReadState::Reading, Some(*at), None), Some(value)),
            Some(Load::Ready { value, at }) => {
                (info(ReadState::Ready, Some(*at), None), Some(value))
            }
            Some(Load::Failed { error, at }) => (
                info(ReadState::Failed, Some(*at), Some(error.clone())),
                None,
            ),
            Some(Load::NeedsVpn { at }) => (info(ReadState::NeedsVpn, Some(*at), None), None),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ItemKind {
    Slurm,
    Ssh,
    Local,
    Kaggle,
    HuggingFace,
}

impl From<TargetKind> for ItemKind {
    fn from(kind: TargetKind) -> Self {
        match kind {
            TargetKind::Slurm => ItemKind::Slurm,
            TargetKind::Ssh => ItemKind::Ssh,
            TargetKind::Local => ItemKind::Local,
            TargetKind::Hf => ItemKind::HuggingFace,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ListItem {
    pub key: String,
    pub kind: ItemKind,
    pub title: String,
    pub subtitle: String,
    pub status: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TargetDetail {
    pub key: String,
    pub name: String,
    pub title: String,
    pub kind: ItemKind,
    pub kind_label: String,
    pub host: Option<String>,
    /// The remote work folder, `~` when none is set.
    pub workdir: String,
    pub scope: Scope,
    pub scope_label: String,
    pub read: ReadInfo,
    pub vpn: Option<VpnView>,
    pub cluster: Option<ClusterView>,
    /// What an SSH server answered to `hostname`.
    pub hostname: Option<String>,
    pub siblings: Vec<SiblingView>,
    pub ssh_command: Option<String>,
}

/// Only the selected item's detail is filled.
#[derive(Debug, Clone, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub target: Option<TargetDetail>,
    pub local: Option<LocalDetail>,
    pub kaggle: Option<KaggleDetail>,
    pub hugging_face: Option<HuggingFaceDetail>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ComputeOverview {
    /// Why the targets files could not be read.
    pub error: Option<String>,
    pub items: Vec<ListItem>,
    pub selected: String,
    pub detail: Detail,
    pub personal_file: Option<String>,
    pub project_file: String,
}

/// A project card a job can belong to.
#[derive(Debug, Clone)]
pub struct CardRef {
    pub id: String,
    pub title: String,
}

pub struct Context<'a> {
    pub catalog: &'a Catalog,
    pub reads: &'a Reads,
    pub files: &'a Files,
    pub cards: &'a [CardRef],
}

/// The selected item, or the first one when nothing (or something removed) was selected.
pub fn selected(catalog: &Catalog, reads: &Reads) -> Item {
    reads
        .selected
        .clone()
        .filter(|item| catalog.has(item))
        .unwrap_or_else(|| catalog.first_item())
}

pub fn overview(context: &Context) -> ComputeOverview {
    let selected = selected(context.catalog, context.reads);
    ComputeOverview {
        error: context.catalog.error.clone(),
        items: items(context.catalog, context.reads),
        selected: selected.key(),
        detail: detail(context, &selected),
        personal_file: context
            .files
            .personal
            .as_ref()
            .map(|path| path.display().to_string()),
        project_file: context.files.project.display().to_string(),
    }
}

fn items(catalog: &Catalog, reads: &Reads) -> Vec<ListItem> {
    let mut items: Vec<ListItem> = catalog
        .targets
        .iter()
        .map(|(name, target)| {
            let (status, tone) = target_status(name, target, reads);
            ListItem {
                key: Item::Target(name.clone()).key(),
                kind: target.kind.into(),
                title: catalog::title(name, target),
                subtitle: catalog::subtitle(target),
                status,
                tone,
            }
        })
        .collect();
    let (status, tone) = local_status(reads.local.as_ref());
    items.push(fixed(
        Item::Local,
        ItemKind::Local,
        "This computer",
        "GPUs, memory and disk here",
        status,
        tone,
    ));
    let (status, tone) = hub_status(reads.kaggle.as_ref(), |_| true);
    items.push(fixed(
        Item::Kaggle,
        ItemKind::Kaggle,
        "Kaggle",
        "Notebooks and datasets",
        status,
        tone,
    ));
    let (status, tone) = hub_status(reads.hugging_face.as_ref(), Option::is_some);
    items.push(fixed(
        Item::HuggingFace,
        ItemKind::HuggingFace,
        "Hugging Face",
        "Hub account and repositories",
        status,
        tone,
    ));
    items
}

fn fixed(
    item: Item,
    kind: ItemKind,
    title: &str,
    subtitle: &str,
    status: String,
    tone: Tone,
) -> ListItem {
    ListItem {
        key: item.key(),
        kind,
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        status,
        tone,
    }
}

/// A VPN problem first (it explains everything else), then how the last read went.
pub fn target_status(name: &str, target: &Target, reads: &Reads) -> (String, Tone) {
    let vpn = target.vpn.as_ref().and_then(|vpn| reads.vpn(name, vpn));
    match vpn {
        Some(VpnLoad::Connecting) => return ("Connecting the VPN…".into(), Tone::Busy),
        Some(VpnLoad::Known {
            state: VpnState::Disconnected,
            ..
        }) => return ("Connect the VPN".into(), Tone::Warn),
        Some(VpnLoad::Known {
            state: VpnState::Elsewhere { gateway },
            ..
        }) => return (format!("VPN is on {gateway}"), Tone::Warn),
        _ => {}
    }
    match reads.target(name, target) {
        None => ("Not read yet".into(), Tone::Neutral),
        Some(Load::Reading { .. }) => ("Reading…".into(), Tone::Busy),
        Some(Load::NeedsVpn { .. }) => ("Connect the VPN".into(), Tone::Warn),
        Some(Load::Failed { .. }) => ("Could not connect".into(), Tone::Bad),
        Some(Load::Ready {
            value: TargetRead::Server { hostname },
            ..
        }) => (format!("Reachable · {hostname}"), Tone::Good),
        Some(Load::Ready {
            value: TargetRead::Cluster(snapshot),
            ..
        }) => cluster::summary(snapshot),
    }
}

/// Below this much free disk, this computer is shown as a warning.
pub const LOW_DISK_KB: u64 = 10 * 1_048_576;

pub fn local_status(load: Option<&Load<rlab_core::compute::local::Snapshot>>) -> (String, Tone) {
    match load {
        Some(Load::Ready { value, .. }) => {
            let low = value.disk_free_kb < LOW_DISK_KB;
            let text = format!(
                "{} disk free",
                size_words(value.disk_free_kb as f64 * 1024.0)
            );
            (text, if low { Tone::Warn } else { Tone::Good })
        }
        Some(Load::Failed { .. }) => ("Could not read".into(), Tone::Bad),
        Some(Load::Reading { .. }) => ("Reading…".into(), Tone::Busy),
        Some(Load::NeedsVpn { .. }) | None => ("Not read yet".into(), Tone::Neutral),
    }
}

fn hub_status<T>(load: Option<&Load<T>>, signed_in: impl Fn(&T) -> bool) -> (String, Tone) {
    match load {
        Some(Load::Ready { value, .. }) if signed_in(value) => ("Connected".into(), Tone::Good),
        Some(Load::Ready { .. }) => ("Not signed in".into(), Tone::Warn),
        Some(Load::Failed { .. }) => ("Could not read".into(), Tone::Bad),
        Some(Load::Reading { .. }) => ("Reading…".into(), Tone::Busy),
        Some(Load::NeedsVpn { .. }) | None => ("Not read yet".into(), Tone::Neutral),
    }
}

fn detail(context: &Context, selected: &Item) -> Detail {
    let reads = context.reads;
    match selected {
        Item::Target(name) => Detail {
            target: context
                .catalog
                .get(name)
                .map(|target| target_detail(context, name, target)),
            ..Detail::default()
        },
        Item::Local => Detail {
            local: Some(hubs::local(reads.local.as_ref())),
            ..Detail::default()
        },
        Item::Kaggle => Detail {
            kaggle: Some(hubs::kaggle(reads.kaggle.as_ref())),
            ..Detail::default()
        },
        Item::HuggingFace => Detail {
            hugging_face: Some(hubs::hugging_face(reads.hugging_face.as_ref())),
            ..Detail::default()
        },
    }
}

fn target_detail(context: &Context, name: &str, target: &Target) -> TargetDetail {
    let load = context.reads.target(name, target);
    let (read, value) = ReadInfo::of(load);
    let (cluster, hostname) = match value {
        Some(TargetRead::Cluster(snapshot)) => (Some(cluster::view(snapshot, context.cards)), None),
        Some(TargetRead::Server { hostname }) => (None, Some(hostname.clone())),
        None => (None, None),
    };
    let scope = context.catalog.scope_of(name);
    TargetDetail {
        key: Item::Target(name.to_string()).key(),
        name: name.to_string(),
        title: catalog::title(name, target),
        kind: target.kind.into(),
        kind_label: target.kind.label().to_string(),
        host: target.host.clone(),
        workdir: target.workdir.clone().unwrap_or_else(|| "~".to_string()),
        scope,
        scope_label: scope.label().to_string(),
        read,
        vpn: target
            .vpn
            .as_ref()
            .map(|config| vpn::view(name, config, context.reads.vpn(name, config))),
        cluster,
        hostname,
        siblings: cluster::siblings(name, context.catalog, context.reads),
        ssh_command: target.host.as_ref().map(|host| format!("ssh {host}")),
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
