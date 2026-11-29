//! One Slurm account's view of its cluster: free capacity with a tone for each figure, the
//! account's limits as meters, the nodes, its jobs (Assay's linked to their card), recent
//! jobs, storage, and the other accounts on the same machine.

use rlab_core::compute::slurm::Snapshot;
use serde::Serialize;

use super::catalog::{Catalog, Item};
use super::jobs::{self, JobView, RecentJob};
use super::store::{Reads, TargetRead};
use super::view::{CardRef, ReadInfo, ReadState, Tone};
use super::words::{duration_words, wait_reason};

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Free {
    pub label: String,
    pub free: u32,
    pub total: u32,
    pub tone: Tone,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WaitReason {
    pub reason: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Capacity {
    pub gpus: Free,
    /// Per GPU type or MIG slice, e.g. `4g.40gb`.
    pub gpu_types: Vec<Free>,
    pub cpus: Free,
    pub nodes: u32,
    pub memory_free_bytes: f64,
    pub memory_total_bytes: f64,
    pub memory_tone: Tone,
    pub running: u32,
    pub waiting: u32,
    /// The three most common reasons jobs wait, in plain words.
    pub wait_reasons: Vec<WaitReason>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Meter {
    pub label: String,
    pub used: u32,
    pub max: Option<u32>,
    pub tone: Tone,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LimitsView {
    pub qos: String,
    pub fairshare: Option<f64>,
    /// Said when fair-share is low enough to push this account's jobs back.
    pub fairshare_note: Option<String>,
    pub meters: Vec<Meter>,
    pub wall_time: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NodeView {
    pub name: String,
    pub state: String,
    pub tone: Tone,
    pub cpus_alloc: u32,
    pub cpus_total: u32,
    pub memory_free_bytes: f64,
    pub memory_total_bytes: f64,
    /// Free GPUs by type; empty when none is free.
    pub free_gpus: Vec<Free>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StorageView {
    pub mount: String,
    pub used_bytes: f64,
    pub size_bytes: f64,
    pub tone: Tone,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ClusterView {
    pub partition: String,
    pub capacity: Capacity,
    pub limits: Option<LimitsView>,
    pub nodes: Vec<NodeView>,
    pub jobs: Vec<JobView>,
    pub recent: Vec<RecentJob>,
    pub storage: Option<StorageView>,
    /// The size of the Assay work folder, when it exists.
    pub workdir_bytes: Option<f64>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SiblingView {
    pub key: String,
    pub label: String,
    pub state: ReadState,
    pub summary: String,
}

/// Free capacity: none left is bad, under a fifth is a warning.
fn free_tone(free: u32, total: u32) -> Tone {
    if total == 0 || free == 0 {
        Tone::Bad
    } else if free * 5 < total {
        Tone::Warn
    } else {
        Tone::Good
    }
}

/// Use against a limit: at the limit is bad, three quarters of it a warning.
fn used_tone(used: u32, max: Option<u32>) -> Tone {
    match max {
        None => Tone::Neutral,
        Some(max) if used >= max => Tone::Bad,
        Some(max) if used * 4 >= max * 3 => Tone::Warn,
        Some(_) => Tone::Good,
    }
}

fn free(label: &str, free: u32, total: u32) -> Free {
    Free {
        label: label.to_string(),
        free,
        total,
        tone: free_tone(free, total),
    }
}

const MB: f64 = 1024.0 * 1024.0;

pub fn view(snapshot: &Snapshot, cards: &[CardRef]) -> ClusterView {
    ClusterView {
        partition: snapshot.partition.clone(),
        capacity: capacity(snapshot),
        limits: limits(snapshot),
        nodes: snapshot.nodes.iter().map(node).collect(),
        jobs: snapshot
            .jobs
            .iter()
            .map(|job| jobs::job_view(job, cards))
            .collect(),
        recent: snapshot.recent.iter().rev().map(jobs::recent).collect(),
        storage: snapshot.storage.as_ref().map(|storage| {
            let used = storage.used_kb as f64 * 1024.0;
            let size = storage.size_kb as f64 * 1024.0;
            let tone = match used / size.max(1.0) {
                share if share >= 0.9 => Tone::Bad,
                share if share >= 0.75 => Tone::Warn,
                _ => Tone::Good,
            };
            StorageView {
                mount: storage.mount.clone(),
                used_bytes: used,
                size_bytes: size,
                tone,
            }
        }),
        workdir_bytes: snapshot.workdir_kb.map(|kb| kb as f64 * 1024.0),
    }
}

fn capacity(snapshot: &Snapshot) -> Capacity {
    let gpus = snapshot.gpus();
    let left = |total: u32, used: u32| total.saturating_sub(used);
    let gpus_free: u32 = gpus
        .values()
        .map(|count| left(count.total, count.used))
        .sum();
    let gpus_total: u32 = gpus.values().map(|count| count.total).sum();
    let nodes = &snapshot.nodes;
    let cpus_free: u32 = nodes.iter().map(|n| left(n.cpus_total, n.cpus_alloc)).sum();
    let cpus_total: u32 = nodes.iter().map(|n| n.cpus_total).sum();
    let memory_free: u64 = nodes.iter().map(|n| n.mem_free_mb).sum();
    let memory_total: u64 = nodes.iter().map(|n| n.mem_total_mb).sum();
    let memory_tone = match memory_free as f64 / (memory_total as f64).max(1.0) {
        share if share <= 0.0 => Tone::Bad,
        share if share < 0.2 => Tone::Warn,
        _ => Tone::Good,
    };
    Capacity {
        gpus: free("GPUs", gpus_free, gpus_total),
        gpu_types: gpus
            .iter()
            .map(|(kind, count)| free(kind, left(count.total, count.used), count.total))
            .collect(),
        cpus: free("CPUs", cpus_free, cpus_total),
        nodes: nodes.len() as u32,
        memory_free_bytes: memory_free as f64 * MB,
        memory_total_bytes: memory_total as f64 * MB,
        memory_tone,
        running: snapshot.running,
        waiting: snapshot.pending,
        wait_reasons: snapshot
            .pending_reasons
            .iter()
            .take(3)
            .map(|(code, count)| WaitReason {
                reason: wait_reason(code),
                count: *count,
            })
            .collect(),
    }
}

/// Below this fair-share, recent use noticeably lowers the account's priority.
const LOW_FAIRSHARE: f64 = 0.25;

fn limits(snapshot: &Snapshot) -> Option<LimitsView> {
    let limits = snapshot.limits.as_ref()?;
    let (gpus, cpus, jobs) = snapshot.in_use();
    let meter = |label: &str, used: u32, max: Option<u32>| Meter {
        label: label.to_string(),
        used,
        max,
        tone: used_tone(used, max),
    };
    let fairshare_note = snapshot
        .fairshare
        .filter(|share| *share < LOW_FAIRSHARE)
        .map(|_| {
            "Recent use lowers this account's priority, so its jobs may wait longer.".to_string()
        });
    Some(LimitsView {
        qos: limits.qos.clone(),
        fairshare: snapshot.fairshare,
        fairshare_note,
        meters: vec![
            meter("GPUs", gpus, limits.max_gpus),
            meter("CPUs", cpus, limits.max_cpus),
            meter("Running jobs", jobs, limits.max_jobs),
        ],
        wall_time: limits
            .max_wall
            .as_deref()
            .map_or("no limit".to_string(), duration_words),
    })
}

fn node(node: &rlab_core::compute::slurm::Node) -> NodeView {
    let state = &node.state;
    let tone = if state.contains("drain") || state.contains("down") {
        Tone::Bad
    } else if ["mix", "idle", "alloc"]
        .iter()
        .any(|ok| state.starts_with(ok))
    {
        Tone::Good
    } else {
        Tone::Warn
    };
    NodeView {
        name: node.name.clone(),
        state: state.clone(),
        tone,
        cpus_alloc: node.cpus_alloc,
        cpus_total: node.cpus_total,
        memory_free_bytes: node.mem_free_mb as f64 * MB,
        memory_total_bytes: node.mem_total_mb as f64 * MB,
        free_gpus: node
            .gpus
            .iter()
            .filter(|(_, count)| count.total > count.used)
            .map(|(kind, count)| free(kind, count.total - count.used, count.total))
            .collect(),
    }
}

fn jobs_word(count: u32) -> String {
    match count {
        0 => "no jobs of yours running".to_string(),
        1 => "1 of your jobs running".to_string(),
        n => format!("{n} of your jobs running"),
    }
}

/// The list's line for a cluster: free GPUs and the account's running jobs.
pub fn summary(snapshot: &Snapshot) -> (String, Tone) {
    let free: u32 = snapshot
        .gpus()
        .values()
        .map(|count| count.total.saturating_sub(count.used))
        .sum();
    let (_, _, jobs) = snapshot.in_use();
    let gpus = if free == 1 {
        "1 GPU free".to_string()
    } else {
        format!("{free} GPUs free")
    };
    let tone = if free > 0 { Tone::Good } else { Tone::Warn };
    (format!("{gpus} · {}", jobs_word(jobs)), tone)
}

/// Other accounts on the same machine: their own limits add to what can run.
pub fn siblings(name: &str, catalog: &Catalog, reads: &Reads) -> Vec<SiblingView> {
    catalog
        .same_cluster(name)
        .into_iter()
        .filter_map(|other| {
            let target = catalog.get(&other)?;
            let label = target.label.clone().unwrap_or_else(|| other.clone());
            let (info, value) = ReadInfo::of(reads.target(&other, target));
            let summary = match (value, info.state) {
                (Some(TargetRead::Cluster(snapshot)), _) => sibling_use(snapshot),
                (_, ReadState::Reading) => "reading…".to_string(),
                (_, ReadState::NeedsVpn) => "needs its VPN".to_string(),
                (_, ReadState::Failed) => "could not read".to_string(),
                _ => "open to read".to_string(),
            };
            Some(SiblingView {
                key: Item::Target(other).key(),
                label,
                state: info.state,
                summary,
            })
        })
        .collect()
}

fn sibling_use(snapshot: &Snapshot) -> String {
    let (gpus, _, jobs) = snapshot.in_use();
    let max = snapshot
        .limits
        .as_ref()
        .and_then(|limits| limits.max_gpus)
        .map_or("?".to_string(), |max| max.to_string());
    let jobs = if jobs == 1 {
        "1 job".to_string()
    } else {
        format!("{jobs} jobs")
    };
    format!("{gpus} of {max} GPUs, {jobs}")
}

#[cfg(test)]
#[path = "cluster_tests.rs"]
mod tests;
