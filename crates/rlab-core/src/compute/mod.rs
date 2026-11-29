//! What external compute can do right now: a Slurm cluster's free capacity, the
//! researcher's limits, jobs, storage and files; this computer; and the Kaggle and
//! Hugging Face accounts. Every call here may wait on the network, so callers run them in
//! the background. Nothing here changes anything except [`files::cancel_job`].

pub mod files;
pub mod hf_jobs;
pub mod hubs;
pub mod local;
pub mod slurm;

use std::process::{Command, Stdio};

use crate::error::{Error, Result};

/// Run `script` with bash on `host` over the system ssh (the researcher's keys and agent;
/// Assay never handles them). `BatchMode` makes a missing key fail instead of prompting.
pub fn ssh(host: &str, script: &str) -> Result<String> {
    let output = Command::new("ssh")
        .args(crate::util::ssh::shared_connection_options())
        .args([
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
            "-o",
            "ServerAliveInterval=10",
            "-o",
            "ServerAliveCountMax=2",
            // Whatever `host` holds, ssh reads it as the destination, never as an option.
            "--",
            host,
            "bash",
            "-s",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child
                .stdin
                .take()
                .expect("stdin is piped")
                .write_all(script.as_bytes())?;
            child.wait_with_output()
        })
        .map_err(Error::io("ssh"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(Error::Config(format!("ssh {host}: {}", stderr.trim())))
}

/// Single-quote `value` for a POSIX shell.
pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Split output made of `@@name` marker lines into named sections.
fn sections(text: &str) -> std::collections::HashMap<String, Vec<String>> {
    let mut map = std::collections::HashMap::new();
    let mut current = String::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("@@") {
            current = name.trim().to_string();
            map.entry(current.clone()).or_insert_with(Vec::new);
        } else if !current.is_empty() {
            map.entry(current.clone())
                .or_insert_with(Vec::new)
                .push(line.to_string());
        }
    }
    map
}
