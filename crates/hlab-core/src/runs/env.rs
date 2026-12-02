//! What a run ran on: code version, GPU, driver and locked dependencies.

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::util::hash::file_sha256 as hash_file;

fn output(program: &str, args: &[&str], dir: &Path) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A snapshot of the environment. Missing tools give `null`, never an error: a run on
/// a machine without git or a GPU is still a valid run.
pub fn capture(root: &Path) -> Value {
    let dirty = output("git", &["status", "--porcelain"], root).map(|status| !status.is_empty());
    let gpu = output(
        "nvidia-smi",
        &[
            "--query-gpu=name,driver_version,memory.total",
            "--format=csv,noheader",
        ],
        root,
    );
    let lock = root.join("uv.lock");
    json!({
        "git_rev": output("git", &["rev-parse", "HEAD"], root),
        "git_dirty": dirty,
        "gpu": gpu,
        "uv_lock_sha256": lock.exists().then(|| hash_file(&lock).ok()).flatten(),
        "host": output("hostname", &[], root),
    })
}
