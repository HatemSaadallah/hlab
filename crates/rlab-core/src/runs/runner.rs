//! Starting runs and following them, on any target.
//!
//! A run executes the card's `run.sh` with these variables set:
//! `RLAB_CARD`, `RLAB_RUN`, `RLAB_RUN_DIR`, `RLAB_METRICS` (where to write metrics) and,
//! for smoke runs, `RLAB_SMOKE=1` (the script should stop after a few steps).
//! The run writes its exit code to `exit_code` in the run folder when it ends.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use super::env::capture;
use super::record::{self, RunKind, RunRecord, RunState};
use super::targets::{self, Target, TargetKind};
use crate::error::{Error, Result};

/// Folders never copied to a remote target.
const SYNC_EXCLUDES: [&str; 5] = [
    ".venv",
    "artifacts",
    ".git",
    "research/.rlab",
    "__pycache__",
];

pub fn run_script(card_id: &str) -> String {
    format!("research/experiments/{card_id}/run.sh")
}

pub fn start(root: &Path, card_id: &str, target_name: &str, kind: RunKind) -> Result<RunRecord> {
    if !root.join(run_script(card_id)).exists() {
        return Err(Error::Config(format!(
            "{} does not exist",
            run_script(card_id)
        )));
    }
    let target = targets::find(root, target_name)?;
    super::budget::check(root, card_id)?;
    let mut run = RunRecord {
        run: record::next_id(root, card_id)?,
        card: card_id.to_string(),
        kind,
        target: target_name.to_string(),
        started_ms: now_ms(),
        job_id: None,
        remote_dir: None,
        environment: capture(root),
        config_hash: config_hash(root, card_id),
    };
    run.save(root)?;
    match target.kind {
        TargetKind::Local => start_local(root, &run)?,
        TargetKind::Ssh | TargetKind::Slurm => start_remote(root, &mut run, target_name, &target)?,
    }
    run.save(root)?;
    Ok(run)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// One hash over the card's config and run script, so repeats of a run can be found.
pub fn config_hash(root: &Path, card_id: &str) -> Option<String> {
    let dir = root.join("research/experiments").join(card_id);
    let parts: Vec<String> = ["config.yaml", "run.sh"]
        .iter()
        .filter_map(|name| crate::workflow::hash_file(&dir.join(name)).ok())
        .collect();
    (!parts.is_empty()).then(|| parts.join(":"))
}

/// The shell command that runs the script and records its exit code.
/// `dir` is the run folder relative to the project root on the machine running it.
fn wrapped(run: &RunRecord, dir: &str) -> String {
    let smoke = if run.kind == RunKind::Smoke {
        "RLAB_SMOKE=1 "
    } else {
        ""
    };
    format!(
        "export RLAB_CARD={card} RLAB_RUN={id} RLAB_RUN_DIR=\"$PWD/{dir}\" RLAB_METRICS=\"$PWD/{dir}/metrics.jsonl\"; \
         {smoke}bash {script} > {dir}/log.txt 2>&1; echo $? > {dir}/exit_code",
        card = run.card,
        id = run.run,
        script = run_script(&run.card),
    )
}

fn relative_dir(run: &RunRecord) -> String {
    format!("research/experiments/{}/runs/{}", run.card, run.run)
}

/// Run in a new session (`setsid --fork`) so it outlives rlab and is not its child.
fn start_local(root: &Path, run: &RunRecord) -> Result<()> {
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

fn project_name(root: &Path) -> String {
    crate::project::scaffold::package_name(root)
}

fn remote_project(target: &Target, name: &str, root: &Path) -> Result<String> {
    Ok(format!(
        "{}/{}",
        target.workdir(name)?.trim_end_matches('/'),
        project_name(root)
    ))
}

fn start_remote(root: &Path, run: &mut RunRecord, name: &str, target: &Target) -> Result<()> {
    let host = target.host(name)?;
    let project = remote_project(target, name, root)?;
    let dir = relative_dir(run);
    ssh(host, &format!("mkdir -p {project}"))?;
    push(root, host, &project)?;
    let setup = target
        .env_setup
        .as_deref()
        .map(|setup| format!("{setup}; "))
        .unwrap_or_default();
    let command = if target.kind == TargetKind::Slurm {
        let script = format!(
            "{}\ncd {project}\n{setup}\n{}\n",
            targets::sbatch_header(
                target,
                &format!("{}-{}", run.card, run.run),
                &format!("{dir}/slurm.txt")
            ),
            wrapped(run, &dir)
        );
        let local_script = run.dir(root).join("job.sbatch");
        std::fs::write(&local_script, script).map_err(|source| Error::Io {
            path: local_script.clone(),
            source,
        })?;
        push(root, host, &project)?;
        format!("cd {project} && sbatch --parsable {dir}/job.sbatch")
    } else {
        format!(
            "cd {project} && mkdir -p {dir} && {setup}nohup bash -c '{}' > /dev/null 2>&1 &",
            wrapped(run, &dir).replace('\'', "'\\''")
        )
    };
    let output = ssh(host, &command)?;
    if target.kind == TargetKind::Slurm {
        run.job_id = Some(
            output
                .trim()
                .split(';')
                .next()
                .unwrap_or_default()
                .to_string(),
        );
    }
    run.remote_dir = Some(format!("{project}/{dir}"));
    Ok(())
}

pub fn ssh(host: &str, command: &str) -> Result<String> {
    let output = Command::new("ssh")
        .args(["-o", "BatchMode=yes", host, command])
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Io {
            path: "ssh".into(),
            source,
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Config(format!(
            "ssh {host} failed: {}",
            stderr.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn rsync(args: &[String]) -> Result<()> {
    let status = Command::new("rsync")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .map_err(|source| Error::Io {
            path: "rsync".into(),
            source,
        })?;
    if !status.success() {
        return Err(Error::Config(format!("rsync exited with {status}")));
    }
    Ok(())
}

/// Copy the project (without environments, artifacts and git) to the target.
fn push(root: &Path, host: &str, project: &str) -> Result<()> {
    let mut args = vec!["-az".to_string()];
    for exclude in SYNC_EXCLUDES {
        args.push(format!("--exclude={exclude}"));
    }
    args.push(format!("{}/", root.display()));
    args.push(format!("{host}:{project}/"));
    rsync(&args)
}

/// Bring a remote run's folder (log, metrics, exit code) back into the project.
pub fn fetch(root: &Path, run: &RunRecord) -> Result<()> {
    let (Some(remote), Ok(target)) = (&run.remote_dir, targets::find(root, &run.target)) else {
        return Ok(());
    };
    let host = target.host(&run.target)?;
    let local = run.dir(root);
    rsync(&[
        "-az".to_string(),
        format!("{host}:{remote}/"),
        format!("{}/", local.display()),
    ])
}

/// The run's state, fetching remote runs first. A Slurm job that left the queue
/// without writing an exit code was killed or failed to start.
pub fn refresh(root: &Path, run: &RunRecord) -> Result<RunState> {
    if run.remote_dir.is_some() {
        fetch(root, run)?;
    }
    let state = run.local_state(root);
    if state != RunState::Running {
        return Ok(state);
    }
    let Some(job) = &run.job_id else {
        return Ok(state);
    };
    let target = targets::find(root, &run.target)?;
    let queued = ssh(
        target.host(&run.target)?,
        &format!("squeue -h -j {job} -o %T"),
    )?;
    if queued.trim().is_empty() {
        return Ok(RunState::Finished(-1));
    }
    Ok(RunState::Running)
}

/// Stop a run: kill the local process group, or `scancel` the Slurm job.
pub fn cancel(root: &Path, run: &RunRecord) -> Result<()> {
    if let Some(job) = &run.job_id {
        let target = targets::find(root, &run.target)?;
        ssh(target.host(&run.target)?, &format!("scancel {job}"))?;
        return Ok(());
    }
    let pattern = format!("RLAB_RUN={} ", run.run);
    let status = Command::new("pkill")
        .args(["-f", &format!("RLAB_CARD={} {pattern}", run.card)])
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

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, relative: &str, text: &str) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn wait_for_finish(root: &Path, run: &RunRecord) -> RunState {
        for _ in 0..100 {
            if let RunState::Finished(code) = run.local_state(root) {
                return RunState::Finished(code);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        RunState::Running
    }

    #[test]
    fn local_run_writes_log_metrics_and_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let script = "echo started\necho '{\"step\": 1, \"loss\": 0.5}' >> \"$RLAB_METRICS\"\necho \"smoke=$RLAB_SMOKE\"\n";
        write(dir.path(), &run_script("e0001"), script);
        let run = start(dir.path(), "e0001", targets::LOCAL, RunKind::Smoke).unwrap();
        assert_eq!(run.run, "r1");
        assert_eq!(wait_for_finish(dir.path(), &run), RunState::Finished(0));
        let log = std::fs::read_to_string(run.dir(dir.path()).join("log.txt")).unwrap();
        assert!(log.contains("smoke=1"));
        let metrics = std::fs::read_to_string(run.dir(dir.path()).join("metrics.jsonl")).unwrap();
        assert!(metrics.contains("\"loss\": 0.5"));
    }

    #[test]
    fn failing_script_records_its_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &run_script("e0001"), "exit 3\n");
        let run = start(dir.path(), "e0001", targets::LOCAL, RunKind::Full).unwrap();
        assert_eq!(wait_for_finish(dir.path(), &run), RunState::Finished(3));
        let second = start(dir.path(), "e0001", targets::LOCAL, RunKind::Full).unwrap();
        assert_eq!(second.run, "r2");
    }

    #[test]
    fn missing_run_script_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(start(dir.path(), "e0001", targets::LOCAL, RunKind::Full).is_err());
    }
}
