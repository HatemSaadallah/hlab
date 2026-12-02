//! Runs on this machine, in their own session so they outlive the studio.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{Runner, relative_dir, wrapped};
use crate::error::{Error, Result};
use crate::runs::record::RunRecord;
use crate::types::RunState;

pub struct LocalRunner;

/// Start `command` detached from the studio's console and its Ctrl+C, without flashing a
/// console window.
#[cfg(windows)]
fn new_session(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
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
    /// Start the run detached so it is not stopped when the studio exits.
    ///
    /// On Unix, a shell in its own session backgrounds the run and exits (works on Linux
    /// and macOS alike; macOS has no `setsid` command). On Windows, Git Bash is spawned
    /// directly in its own headless process group and its Windows PID is written to `pid`
    /// so [`cancel`](Self::cancel) can stop the whole process tree via `taskkill`.
    fn launch(&self, root: &Path, run: &mut RunRecord) -> Result<()> {
        #[cfg(windows)]
        {
            let script = wrapped(run, &relative_dir(run));
            let mut command = crate::util::shell::bash()?;
            command
                .args(["-c", &script])
                .current_dir(root)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            new_session(&mut command);
            let child = command.spawn().map_err(Error::io("bash"))?;
            let pid_file = run.dir(root).join("pid");
            crate::util::fs::write_atomic(&pid_file, format!("{}\n", child.id()))?;
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let script = format!("( {} ) &", wrapped(run, &relative_dir(run)));
            let mut command = crate::util::shell::bash()?;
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
    }

    fn refresh(&self, root: &Path, run: &RunRecord) -> Result<RunState> {
        Ok(run.local_state(root))
    }

    /// Stop the whole run (its script and everything the script started) and record exit
    /// code 130 (interrupted).
    fn cancel(&self, root: &Path, run: &RunRecord) -> Result<()> {
        #[cfg(windows)]
        {
            cancel_windows(root, run)
        }
        #[cfg(not(windows))]
        {
            cancel_unix(root, run)
        }
    }
}

#[cfg(windows)]
fn cancel_windows(root: &Path, run: &RunRecord) -> Result<()> {
    let pid_file = run.dir(root).join("pid");
    let Some(text) = crate::util::fs::read_optional(&pid_file)? else {
        return Err(Error::Config(format!(
            "no running process found for {}",
            run.run
        )));
    };
    let pid = text
        .trim()
        .parse::<u32>()
        .map_err(|_| Error::Config(format!("invalid process id recorded for {}", run.run)))?;
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(Error::io("taskkill"))?;
    if !status.success() && run.local_state(root) == RunState::Running {
        if status.code() == Some(128) {
            return Err(Error::Config(format!(
                "no running process found for {}",
                run.run
            )));
        }
        return Err(Error::Config(format!(
            "could not stop process {pid} for {}",
            run.run
        )));
    }
    let exit = run.dir(root).join("exit_code");
    crate::util::fs::write_atomic(&exit, "130\n")
}

#[cfg(not(windows))]
fn cancel_unix(root: &Path, run: &RunRecord) -> Result<()> {
    let pattern = format!("HLAB_CARD={} HLAB_RUN={} ", run.card, run.run);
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

/// The process groups of the processes whose command line contains `pattern`, never
/// hlab's own group.
#[cfg(not(windows))]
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

#[cfg(all(not(unix), not(windows)))]
fn own_group() -> Option<u32> {
    None
}
