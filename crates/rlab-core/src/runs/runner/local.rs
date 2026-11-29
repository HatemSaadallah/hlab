//! Runs on this machine, in their own session so they outlive the studio.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{Runner, relative_dir, wrapped};
use crate::error::{Error, Result};
use crate::runs::record::RunRecord;
use crate::types::RunState;

pub struct LocalRunner;

/// Start `command` detached from the studio's console and its Ctrl+C.
#[cfg(windows)]
fn new_session(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

/// Start `command` in a new session, away from the studio's terminal and signals.
#[cfg(unix)]
fn new_session(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: the closure runs in the forked child before exec and only calls setsid,
    // which is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

impl Runner for LocalRunner {
    /// The run is detached: a shell in its own session starts it in the background and
    /// exits, so the run is not the studio's child and survives it. This works on Linux
    /// and macOS alike (macOS has no `setsid` command).
    fn launch(&self, root: &Path, run: &mut RunRecord) -> Result<()> {
        let script = format!("( {} ) &", wrapped(run, &relative_dir(run)));
        let mut command = Command::new("bash");
        command
            .args(["-c", &script])
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        new_session(&mut command);
        let status = command.status().map_err(Error::io("bash"))?;
        if !status.success() {
            return Err(Error::Config(format!(
                "could not start the run: bash exited with {status}"
            )));
        }
        Ok(())
    }

    fn refresh(&self, root: &Path, run: &RunRecord) -> Result<RunState> {
        Ok(run.local_state(root))
    }

    /// Stop the whole run (its script and everything the script started) and record exit
    /// code 130 (interrupted). The run has its own session and process group (see
    /// `launch`), so signalling the group reaches python, uv and their children too.
    fn cancel(&self, root: &Path, run: &RunRecord) -> Result<()> {
        let pattern = format!("RLAB_CARD={} RLAB_RUN={} ", run.card, run.run);
        let groups = process_groups(&pattern)?;
        if groups.is_empty() {
            return Err(Error::Config(format!(
                "no running process found for {}",
                run.run
            )));
        }
        for group in groups {
            // `kill -TERM -- -<pgid>` signals every process in the group.
            Command::new("kill")
                .args(["-TERM", "--", &format!("-{group}")])
                .status()
                .map_err(Error::io("kill"))?;
        }
        let exit = run.dir(root).join("exit_code");
        crate::util::fs::write_atomic(&exit, "130\n")
    }
}

/// The process groups of the processes whose command line contains `pattern`, never
/// Assay's own group.
fn process_groups(pattern: &str) -> Result<std::collections::BTreeSet<u32>> {
    let found = Command::new("pgrep")
        .args(["-f", pattern])
        .output()
        .map_err(Error::io("pgrep"))?;
    let own = own_group();
    let mut groups = std::collections::BTreeSet::new();
    for pid in String::from_utf8_lossy(&found.stdout).split_whitespace() {
        let listed = Command::new("ps")
            .args(["-o", "pgid=", "-p", pid])
            .output()
            .map_err(Error::io("ps"))?;
        let Ok(group) = String::from_utf8_lossy(&listed.stdout)
            .trim()
            .parse::<u32>()
        else {
            continue;
        };
        if group > 1 && Some(group) != own {
            groups.insert(group);
        }
    }
    Ok(groups)
}

#[cfg(unix)]
fn own_group() -> Option<u32> {
    // SAFETY: getpgrp has no preconditions and cannot fail.
    let group = unsafe { libc::getpgrp() };
    u32::try_from(group).ok()
}

#[cfg(not(unix))]
fn own_group() -> Option<u32> {
    None
}
