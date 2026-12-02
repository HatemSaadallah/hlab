//! A Slurm cluster as one account sees it: free GPU slices, CPUs and memory per node on
//! the account's partition, the queue, the account's QoS limits and fair-share, its jobs,
//! recent jobs, and the storage behind its home folder. Read in one ssh call.

use std::collections::BTreeMap;

use super::{quote, sections, ssh};
use crate::error::{Error, Result};
use crate::runs::targets::Target;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GpuCount {
    pub total: u32,
    pub used: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node {
    pub name: String,
    pub state: String,
    pub cpus_alloc: u32,
    pub cpus_total: u32,
    /// Memory the scheduler can still hand out, and the node's total, in MB.
    pub mem_free_mb: u64,
    pub mem_total_mb: u64,
    /// GPU (or MIG slice) type, e.g. `4g.40gb`, to its count.
    pub gpus: BTreeMap<String, GpuCount>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Limits {
    pub qos: String,
    pub max_gpus: Option<u32>,
    pub max_cpus: Option<u32>,
    pub max_jobs: Option<u32>,
    pub max_wall: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Job {
    pub id: String,
    pub name: String,
    pub state: String,
    pub elapsed: String,
    pub limit: String,
    pub gres: String,
    pub cpus: u32,
    /// The node it runs on, or why it waits.
    pub where_or_why: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FinishedJob {
    pub id: String,
    pub name: String,
    pub state: String,
    pub elapsed: String,
    pub resources: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Storage {
    pub mount: String,
    pub size_kb: u64,
    pub used_kb: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub partition: String,
    pub nodes: Vec<Node>,
    pub running: u32,
    pub pending: u32,
    /// Why pending jobs wait, with how many, most common first.
    pub pending_reasons: Vec<(String, u32)>,
    pub limits: Option<Limits>,
    pub fairshare: Option<f64>,
    pub jobs: Vec<Job>,
    pub recent: Vec<FinishedJob>,
    pub storage: Option<Storage>,
    pub workdir_kb: Option<u64>,
}

impl Snapshot {
    /// Free and total GPUs of each type across the partition's nodes.
    pub fn gpus(&self) -> BTreeMap<String, GpuCount> {
        let mut all: BTreeMap<String, GpuCount> = BTreeMap::new();
        for node in &self.nodes {
            for (kind, count) in &node.gpus {
                let entry = all.entry(kind.clone()).or_default();
                entry.total += count.total;
                entry.used += count.used;
            }
        }
        all
    }

    /// GPUs and CPUs the account's own running jobs hold, and how many jobs run.
    pub fn in_use(&self) -> (u32, u32, u32) {
        let running = self.jobs.iter().filter(|job| job.state == "RUNNING");
        running.fold((0, 0, 0), |(gpus, cpus, jobs), job| {
            (gpus + gres_count(&job.gres), cpus + job.cpus, jobs + 1)
        })
    }
}

/// Read the cluster as `target`'s account sees it.
pub fn snapshot(target: &Target, name: &str) -> Result<Snapshot> {
    let host = target.host(name)?;
    let partition = target.partition.clone().unwrap_or_default();
    let workdir = target.workdir.clone().unwrap_or_default();
    let script = format!(
        "export PARTITION={p}; export WORKDIR={w}\n{SCRIPT}",
        p = quote(&partition),
        w = quote(&workdir)
    );
    let output = ssh(host, &script)?;
    let qos = target.qos.as_deref().unwrap_or(&partition);
    let mut snapshot = parse_with(&output, &partition, qos);
    if snapshot.nodes.is_empty() {
        return Err(Error::Config(format!(
            "{name}: Slurm reported no nodes for partition `{partition}`"
        )));
    }
    snapshot.partition = partition;
    Ok(snapshot)
}

/// Read-only commands, each bounded so one slow tool cannot hold the whole snapshot.
const SCRIPT: &str = r#"t() { timeout 20 "$@" 2>/dev/null; }
echo @@nodes; t scontrol show node -o
echo @@assoc; t sacctmgr -nP show assoc user="$USER" format=partition,qos
echo @@qos; t sacctmgr -nP show qos format=name,maxtrespu,maxjobspu,maxwall
echo @@jobs; t squeue -h -u "$USER" -o '%i|%j|%T|%M|%l|%b|%C|%R'
echo @@recent; t sacct -X -n -P -u "$USER" -S now-3days -o JobID,JobName,State,Elapsed,AllocTRES | tail -n 15
echo @@queue; t squeue -h ${PARTITION:+-p "$PARTITION"} -o '%T|%r'
echo @@share; t sshare -h -P -U -o FairShare | head -n 1
echo @@df; df -P -k "$HOME" 2>/dev/null | tail -n 1
echo @@du; if [ -n "$WORKDIR" ] && [ -d "$WORKDIR" ]; then timeout 10 du -sk "$WORKDIR" 2>/dev/null | cut -f1; fi
echo @@gresused; t sinfo -h -N -O NodeList:60,GresUsed:400
true
"#;

pub fn parse(output: &str, partition: &str) -> Snapshot {
    parse_with(output, partition, partition)
}

/// `qos` is the QoS whose limits to show when the account has several.
fn parse_with(output: &str, partition: &str, qos: &str) -> Snapshot {
    let parts = sections(output);
    let lines = |name: &str| parts.get(name).cloned().unwrap_or_default();
    let mut snapshot = Snapshot {
        nodes: lines("nodes")
            .iter()
            .filter_map(|line| node(line, partition))
            .collect(),
        jobs: lines("jobs").iter().filter_map(|line| job(line)).collect(),
        recent: lines("recent")
            .iter()
            .filter_map(|line| finished(line))
            .collect(),
        limits: limits(&lines("assoc"), &lines("qos"), qos),
        fairshare: lines("share")
            .first()
            .and_then(|line| line.trim().parse().ok()),
        storage: lines("df").first().and_then(|line| storage(line)),
        workdir_kb: lines("du")
            .first()
            .and_then(|line| line.trim().parse().ok()),
        ..Snapshot::default()
    };
    apply_used(&lines("gresused"), &mut snapshot.nodes);
    queue(&lines("queue"), &mut snapshot);
    snapshot
}

/// One `scontrol show node -o` line: space-separated `Key=Value` pairs.
fn node(line: &str, partition: &str) -> Option<Node> {
    let fields: BTreeMap<&str, &str> = line
        .split_whitespace()
        .filter_map(|pair| pair.split_once('='))
        .collect();
    let partitions = fields.get("Partitions").copied().unwrap_or_default();
    if !partition.is_empty() && !partitions.split(',').any(|p| p == partition) {
        return None;
    }
    let number = |key: &str| {
        fields
            .get(key)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0)
    };
    let mut gpus: BTreeMap<String, GpuCount> = BTreeMap::new();
    for (kind, count) in gres_list(fields.get("Gres").copied().unwrap_or_default()) {
        gpus.entry(kind).or_default().total = count;
    }
    let total = number("RealMemory");
    Some(Node {
        name: fields.get("NodeName")?.to_string(),
        state: fields
            .get("State")
            .copied()
            .unwrap_or("UNKNOWN")
            .to_lowercase(),
        cpus_alloc: number("CPUAlloc") as u32,
        cpus_total: number("CPUTot") as u32,
        mem_free_mb: total.saturating_sub(number("AllocMem")),
        mem_total_mb: total,
        gpus,
    })
}

/// GPU counts by type in a gres list such as `gpu:4g.40gb:4,gpu:7g.80gb:1(S:0)` (totals)
/// or `gpu:4g.40gb:3(IDX:0-1,3)` (in use). An untyped `gpu:2` counts as type `gpu`.
fn gres_list(gres: &str) -> Vec<(String, u32)> {
    let mut items = Vec::new();
    let mut depth = 0;
    let mut current = String::new();
    // Commas inside `(IDX:0-1,3)` do not separate items.
    for c in gres.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => items.push(std::mem::take(&mut current)),
            _ if depth == 0 => current.push(c),
            _ => {}
        }
    }
    items.push(current);
    items
        .iter()
        .filter_map(|item| {
            let parts: Vec<&str> = item.trim().split(':').collect();
            match parts.as_slice() {
                ["gpu", kind, count] => Some((kind.to_string(), count.parse().ok()?)),
                ["gpu", count] => Some(("gpu".to_string(), count.parse().ok()?)),
                _ => None,
            }
        })
        .collect()
}

/// Add `sinfo -O NodeList,GresUsed` counts (one node per line) to the nodes.
fn apply_used(lines: &[String], nodes: &mut [Node]) {
    for line in lines {
        let mut parts = line.split_whitespace();
        let (Some(name), Some(used)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(node) = nodes.iter_mut().find(|node| node.name == name) else {
            continue;
        };
        for (kind, count) in gres_list(used) {
            node.gpus.entry(kind).or_default().used = count;
        }
    }
}

/// GPUs a job asks for in `%b` form, e.g. `gres/gpu:4g.40gb:1` or `gres:gpu:2`.
fn gres_count(gres: &str) -> u32 {
    gres.split(',')
        .filter(|item| item.contains("gpu"))
        .map(|item| {
            item.rsplit(':')
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(1)
        })
        .sum()
}

fn job(line: &str) -> Option<Job> {
    let f: Vec<&str> = line.split('|').collect();
    if f.len() < 8 {
        return None;
    }
    Some(Job {
        id: f[0].into(),
        name: f[1].into(),
        state: f[2].into(),
        elapsed: f[3].into(),
        limit: f[4].into(),
        gres: if f[5] == "N/A" {
            String::new()
        } else {
            f[5].into()
        },
        cpus: f[6].parse().unwrap_or(0),
        where_or_why: f[7].trim_matches(|c| c == '(' || c == ')').into(),
    })
}

fn finished(line: &str) -> Option<FinishedJob> {
    let f: Vec<&str> = line.split('|').collect();
    if f.len() < 5 || f[0].is_empty() {
        return None;
    }
    Some(FinishedJob {
        id: f[0].into(),
        name: f[1].into(),
        state: f[2].into(),
        elapsed: f[3].into(),
        resources: f[4].into(),
    })
}

/// The QoS that governs the runs (`preferred` when the account has it), with its limits.
fn limits(assoc: &[String], qos_rows: &[String], preferred: &str) -> Option<Limits> {
    let allowed: Vec<&str> = assoc
        .iter()
        .flat_map(|line| line.rsplit('|').next().unwrap_or_default().split(','))
        .collect();
    let pick = if allowed.contains(&preferred) {
        preferred
    } else {
        allowed.first().copied()?
    };
    let row = qos_rows
        .iter()
        .find(|row| row.split('|').next() == Some(pick))?;
    let f: Vec<&str> = row.split('|').collect();
    let tres = |key: &str| {
        f.get(1)?
            .split(',')
            .find_map(|item| item.strip_prefix(key))
            .and_then(|n| n.parse().ok())
    };
    Some(Limits {
        qos: pick.to_string(),
        max_gpus: tres("gres/gpu="),
        max_cpus: tres("cpu="),
        max_jobs: f.get(2).and_then(|n| n.parse().ok()),
        max_wall: f
            .get(3)
            .filter(|wall| !wall.is_empty())
            .map(|wall| wall.to_string()),
    })
}

fn queue(lines: &[String], snapshot: &mut Snapshot) {
    let mut reasons: BTreeMap<String, u32> = BTreeMap::new();
    for line in lines {
        let (state, reason) = line.split_once('|').unwrap_or((line, ""));
        match state {
            "RUNNING" => snapshot.running += 1,
            "PENDING" => {
                snapshot.pending += 1;
                *reasons.entry(reason.to_string()).or_default() += 1;
            }
            _ => {}
        }
    }
    let mut reasons: Vec<(String, u32)> = reasons.into_iter().collect();
    reasons.sort_by_key(|reason| std::cmp::Reverse(reason.1));
    snapshot.pending_reasons = reasons;
}

/// A `df -P -k` line: filesystem, size, used, available, use%, mount.
fn storage(line: &str) -> Option<Storage> {
    let f: Vec<&str> = line.split_whitespace().collect();
    Some(Storage {
        mount: f.get(5)?.to_string(),
        size_kb: f.get(1)?.parse().ok()?,
        used_kb: f.get(2)?.parse().ok()?,
    })
}

#[cfg(test)]
mod tests;
