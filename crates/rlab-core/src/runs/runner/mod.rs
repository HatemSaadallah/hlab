//! Starting runs and following them, on any target.
//!
//! A run executes the card's `run.sh` with these variables set:
//! `RLAB_CARD`, `RLAB_RUN`, `RLAB_RUN_DIR`, `RLAB_METRICS` (where to write metrics) and,
//! for smoke runs, `RLAB_SMOKE=1` (the script should stop after a few steps).
//! The run writes its exit code to `exit_code` in the run folder when it ends.
//!
//! Each kind of target is a [`Runner`]: [`LocalRunner`], [`SshRunner`] and
//! [`SlurmRunner`]. [`start`], [`refresh`] and [`cancel`] pick the right one.

pub mod hf;
mod local;
mod remote;

use std::path::Path;

pub use local::LocalRunner;
pub use remote::{SlurmRunner, SshRunner, ssh};

use super::env::capture;
use super::record::{self, RunRecord};
use super::targets::{self};
use crate::error::{Error, Result};
use crate::types::{RunKind, RunState, TargetKind};

/// Somewhere runs execute.
pub trait Runner {
    /// Start `run` detached. Remote runners record where it runs (`remote_dir`, `job_id`).
    fn launch(&self, root: &Path, run: &mut RunRecord) -> Result<()>;

    /// Bring the run's files back if it runs elsewhere, and report its state.
    fn refresh(&self, root: &Path, run: &RunRecord) -> Result<RunState>;

    /// Stop the run.
    fn cancel(&self, root: &Path, run: &RunRecord) -> Result<()>;

    /// Try again to submit a run the target would not take yet. Returns whether it is
    /// submitted now. Only targets with a job limit ever have such runs.
    fn submit_waiting(&self, _root: &Path, _run: &mut RunRecord) -> Result<bool> {
        Ok(false)
    }
}

/// The exit code of a run that was stopped on purpose.
pub const CANCELLED: i32 = 130;

/// The runner for a named target (`local`, or one from targets.toml).
pub fn runner_for(root: &Path, target_name: &str) -> Result<Box<dyn Runner>> {
    runner_on(target_name, targets::find(root, target_name)?)
}

/// The runner for `target` (named `target_name`), as given.
fn runner_on(target_name: &str, target: targets::Target) -> Result<Box<dyn Runner>> {
    // A remote target behind a VPN is unreachable while the VPN is down: say so first.
    if target.kind != TargetKind::Local {
        super::vpn::require(target_name, &target)?;
    }
    Ok(match target.kind {
        TargetKind::Local => Box::new(LocalRunner),
        TargetKind::Ssh => Box::new(SshRunner::new(target_name, target)?),
        TargetKind::Slurm => Box::new(SlurmRunner::new(target_name, target)?),
        TargetKind::Hf => Box::new(hf::HfRunner::new(&target)?),
    })
}

pub fn run_script(card_id: &str) -> String {
    format!("research/experiments/{card_id}/run.sh")
}

pub fn start(root: &Path, card_id: &str, target_name: &str, kind: RunKind) -> Result<RunRecord> {
    let target = targets::find(root, target_name)?;
    start_on(root, card_id, target_name, target, kind)
}

/// [`start`] on `target` as given, e.g. with this run's Hugging Face flavor and budget.
pub fn start_on(
    root: &Path,
    card_id: &str,
    target_name: &str,
    target: targets::Target,
    kind: RunKind,
) -> Result<RunRecord> {
    if !root.join(run_script(card_id)).exists() {
        return Err(Error::Config(format!(
            "{} does not exist",
            run_script(card_id)
        )));
    }
    let runner = runner_on(target_name, target)?;
    super::budget::check(root, card_id)?;
    if kind == RunKind::Full {
        crate::checker::plan_review::gate(root, card_id)?;
    }
    let mut run = RunRecord {
        run: record::next_id(root, card_id)?,
        card: card_id.to_string(),
        kind,
        target: target_name.to_string(),
        started_ms: record::now_ms(),
        job_id: None,
        remote_dir: None,
        environment: capture(root),
        config_hash: config_hash(root, card_id),
        workflow_revision: crate::project::plan::current_revision(root),
    };
    run.save(root)?;
    if let Err(error) = runner.launch(root, &mut run) {
        // Without this the record would say "running" forever and its agent would wait.
        run.record_not_launched(root, &error.to_string())?;
        return Err(error);
    }
    run.save(root)?;
    Ok(run)
}

/// The run's state; a finished run's outputs are fingerprinted the first time it is seen
/// finished (see [`super::fingerprint`]).
pub fn refresh(root: &Path, run: &RunRecord) -> Result<RunState> {
    let state = refresh_state(root, run)?;
    if matches!(state, RunState::Finished(_)) {
        super::fingerprint::seal(root, run)?;
    }
    Ok(state)
}

fn refresh_state(root: &Path, run: &RunRecord) -> Result<RunState> {
    if let RunState::Finished(code) = run.local_state(root) {
        return Ok(RunState::Finished(code));
    }
    if run.waiting_to_submit(root) {
        let mut waiting = run.clone();
        if runner_for(root, &run.target)?.submit_waiting(root, &mut waiting)? {
            waiting.save(root)?;
            waiting.save_queue_state(root, "PENDING")?;
        }
        return Ok(RunState::Running);
    }
    if run.never_launched(record::now_ms()) {
        return run.record_not_launched(
            root,
            "it never reached the machine (no remote folder was recorded)",
        );
    }
    runner_for(root, &run.target)?.refresh(root, run)
}

pub fn cancel(root: &Path, run: &RunRecord) -> Result<()> {
    if run.waiting_to_submit(root) {
        let line = "Assay cancelled this run before the cluster had room to take it";
        run.record_ended(root, line, CANCELLED)?;
        return Ok(());
    }
    if run.target != targets::LOCAL && run.remote_dir.is_none() {
        run.record_not_launched(root, "it was cancelled before it reached the machine")?;
        return Ok(());
    }
    runner_for(root, &run.target)?.cancel(root, run)
}

/// One hash over the card's config and run script, so repeats of a run can be found.
pub fn config_hash(root: &Path, card_id: &str) -> Option<String> {
    let dir = root.join("research/experiments").join(card_id);
    let parts: Vec<String> = ["config.yaml", "run.sh"]
        .iter()
        .filter_map(|name| crate::util::hash::file_sha256(&dir.join(name)).ok())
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

/// The run folder relative to the project root.
fn relative_dir(run: &RunRecord) -> String {
    format!("research/experiments/{}/runs/{}", run.card, run.run)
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

    #[cfg(unix)]
    #[test]
    fn cancelling_a_local_run_stops_the_processes_it_started() {
        let dir = tempfile::tempdir().unwrap();
        // A child the script starts, like python under uv: its command line does not
        // carry the run's name, so only the process group reaches it.
        let marker = format!("rlab_cancel_child_{}", std::process::id());
        let script = format!("bash -c 'exec -a {marker} sleep 300' &\nwait\n");
        write(dir.path(), &run_script("e0001"), &script);
        let run = start(dir.path(), "e0001", targets::LOCAL, RunKind::Full).unwrap();
        let child_running = || {
            std::process::Command::new("pgrep")
                .args(["-f", &marker])
                .status()
                .unwrap()
                .success()
        };
        let started = std::time::Instant::now();
        while !child_running() && started.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(child_running(), "the run's child never started");
        cancel(dir.path(), &run).unwrap();
        let stopped = std::time::Instant::now();
        while child_running() && stopped.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!child_running(), "cancel left the run's child running");
        assert_eq!(run.local_state(dir.path()), RunState::Finished(130));
    }

    fn remote_run(root: &Path, started_ms: u64) -> RunRecord {
        let run = RunRecord {
            run: "r2".to_string(),
            card: "e0001".to_string(),
            kind: RunKind::Full,
            target: "cluster".to_string(),
            started_ms,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        run.save(root).unwrap();
        run
    }

    #[test]
    fn a_remote_run_that_never_reached_its_machine_ends_with_its_reason() {
        let dir = tempfile::tempdir().unwrap();
        let run = remote_run(dir.path(), 0);
        let state = refresh(dir.path(), &run).unwrap();
        assert_eq!(state, RunState::Finished(record::NOT_LAUNCHED));
        assert_eq!(
            run.local_state(dir.path()),
            RunState::Finished(record::NOT_LAUNCHED)
        );
        let log = std::fs::read_to_string(run.dir(dir.path()).join("log.txt")).unwrap();
        assert!(log.contains("never reached the machine"), "{log}");
    }

    #[test]
    fn a_remote_run_still_being_launched_is_not_given_up_on() {
        let run = remote_run(tempfile::tempdir().unwrap().path(), record::now_ms());
        assert!(!run.never_launched(record::now_ms()));
    }

    #[test]
    fn cancelling_a_remote_run_that_never_launched_needs_no_connection() {
        let dir = tempfile::tempdir().unwrap();
        let run = remote_run(dir.path(), record::now_ms());
        cancel(dir.path(), &run).unwrap();
        assert_eq!(
            run.local_state(dir.path()),
            RunState::Finished(record::NOT_LAUNCHED)
        );
    }

    #[test]
    fn a_failed_launch_is_recorded_so_nothing_waits_for_it() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &run_script("e0001"), "echo hi\n");
        // `.invalid` never resolves, so the launch fails without touching the network.
        let target = "[targets.cluster]\nkind = \"ssh\"\nhost = \"rlab-test.invalid\"\nworkdir = \"/tmp/rlab\"\n";
        write(dir.path(), "research/targets.toml", target);
        assert!(start(dir.path(), "e0001", "cluster", RunKind::Full).is_err());
        let runs = record::list(dir.path(), "e0001").unwrap();
        let [run] = runs.as_slice() else {
            panic!("expected one run record, got {runs:?}");
        };
        assert_eq!(
            run.local_state(dir.path()),
            RunState::Finished(record::NOT_LAUNCHED)
        );
    }

    #[test]
    fn a_run_waiting_to_submit_is_cancelled_without_the_cluster() {
        let dir = tempfile::tempdir().unwrap();
        let mut run = remote_run(dir.path(), record::now_ms());
        run.remote_dir = Some("/x/research/experiments/e0001/runs/r2".to_string());
        run.save(dir.path()).unwrap();
        run.save_queue_state(dir.path(), record::WAITING_TO_SUBMIT)
            .unwrap();
        assert!(run.waiting_to_submit(dir.path()));
        assert!(run.waiting_in_queue(dir.path()));
        cancel(dir.path(), &run).unwrap();
        assert_eq!(run.local_state(dir.path()), RunState::Finished(CANCELLED));
    }

    #[test]
    fn missing_run_script_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(start(dir.path(), "e0001", targets::LOCAL, RunKind::Full).is_err());
    }

    #[test]
    fn local_target_gets_the_local_runner() {
        let dir = tempfile::tempdir().unwrap();
        assert!(runner_for(dir.path(), targets::LOCAL).is_ok());
        assert!(runner_for(dir.path(), "nowhere").is_err());
    }
}
