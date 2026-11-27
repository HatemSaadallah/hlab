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

    /// Kill the run's processes and record exit code 130 (interrupted).
    fn cancel(&self, root: &Path, run: &RunRecord) -> Result<()> {
        let pattern = format!("RLAB_CARD={} RLAB_RUN={} ", run.card, run.run);
        let status = Command::new("pkill")
            .args(["-f", &pattern])
            .status()
            .map_err(Error::io("pkill"))?;
        if !status.success() {
            return Err(Error::Config(format!(
                "no running process found for {}",
                run.run
            )));
        }
        let exit = run.dir(root).join("exit_code");
        crate::util::fs::write_atomic(&exit, "130\n")
    }
}
