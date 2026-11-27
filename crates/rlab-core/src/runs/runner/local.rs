//! Runs on this machine, in their own session so they outlive the studio.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{Runner, relative_dir, wrapped};
use crate::error::{Error, Result};
use crate::runs::record::{RunRecord, RunState};

pub struct LocalRunner;

impl Runner for LocalRunner {
    /// `setsid --fork` detaches the run: it is not the studio's child and survives it.
    fn launch(&self, root: &Path, run: &mut RunRecord) -> Result<()> {
        let status = Command::new("setsid")
            .args(["--fork", "bash", "-c", &wrapped(run, &relative_dir(run))])
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|source| Error::Io {
                path: "setsid".into(),
                source,
            })?;
        if !status.success() {
            return Err(Error::Config(format!(
                "could not start the run: setsid exited with {status}"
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
            .map_err(|source| Error::Io {
                path: "pkill".into(),
                source,
            })?;
        if !status.success() {
            return Err(Error::Config(format!(
                "no running process found for {}",
                run.run
            )));
        }
        let exit = run.dir(root).join("exit_code");
        std::fs::write(&exit, "130\n").map_err(|source| Error::Io { path: exit, source })
    }
}
