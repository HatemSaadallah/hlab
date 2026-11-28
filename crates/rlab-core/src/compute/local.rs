//! This computer: its GPUs, memory and the disk the project is on.

use std::path::Path;
use std::process::Command;

use crate::error::{Error, Result};
use crate::runs::gpu::{self, GpuSample};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub gpus: Vec<GpuSample>,
    pub mem_total_kb: u64,
    pub mem_available_kb: u64,
    pub disk_total_kb: u64,
    pub disk_free_kb: u64,
}

pub fn snapshot(project: &Path) -> Result<Snapshot> {
    let mut snapshot = Snapshot {
        gpus: gpu::sample(None),
        ..Snapshot::default()
    };
    // Only Linux has /proc/meminfo; elsewhere the memory figures stay unknown (zero).
    if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
        let field = |key: &str| {
            meminfo
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
                .unwrap_or(0)
        };
        snapshot.mem_total_kb = field("MemTotal:");
        snapshot.mem_available_kb = field("MemAvailable:");
    }
    let output = Command::new("df")
        .args(["-P", "-k"])
        .arg(project)
        .output()
        .map_err(Error::io("df"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    if let Some(line) = text.lines().nth(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        snapshot.disk_total_kb = f.get(1).and_then(|n| n.parse().ok()).unwrap_or(0);
        snapshot.disk_free_kb = f.get(3).and_then(|n| n.parse().ok()).unwrap_or(0);
    }
    Ok(snapshot)
}
