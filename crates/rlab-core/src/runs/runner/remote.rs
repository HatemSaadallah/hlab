//! Runs on another machine over SSH, or as Slurm jobs submitted through a login node.
//! Code goes over with rsync; logs, metrics and the exit code come back the same way.
//! Assay uses the system `ssh` and `rsync`, so keys stay with OpenSSH.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{Runner, relative_dir, wrapped};
use crate::error::{Error, Result};
use crate::runs::record::{self, RunRecord};
use crate::runs::targets::{self, Target};
use crate::types::RunState;

/// Folders never copied to a remote target.
const SYNC_EXCLUDES: [&str; 5] = [
    ".venv",
    "artifacts",
    ".git",
    "research/.rlab",
    "__pycache__",
];

/// A run on a machine reached over SSH.
pub struct SshRunner {
    host: String,
    workdir: String,
    env_setup: Option<String>,
}

/// A run submitted to Slurm; syncing and fetching work as for [`SshRunner`].
pub struct SlurmRunner {
    remote: SshRunner,
    target: Target,
}

impl SshRunner {
    pub fn new(name: &str, target: Target) -> Result<SshRunner> {
        Ok(SshRunner {
            host: target.host(name)?.to_string(),
            workdir: target.workdir(name)?.trim_end_matches('/').to_string(),
            env_setup: target.env_setup.clone(),
        })
    }

    /// The project's folder on the remote machine.
    fn project_dir(&self, root: &Path) -> String {
        format!(
            "{}/{}",
            self.workdir,
            crate::project::scaffold::package_name(root)
        )
    }

    fn setup_prefix(&self) -> String {
        self.env_setup
            .as_deref()
            .map(|setup| format!("{setup}; "))
            .unwrap_or_default()
    }

    /// Copy the project (without environments, artifacts, git and other runs' folders)
    /// to the remote machine, for launching `run`.
    fn push(&self, root: &Path, run: &RunRecord) -> Result<String> {
        let project = self.project_dir(root);
        ssh(&self.host, &format!("mkdir -p {project}"))?;
        rsync(&push_args(root, &self.host, &project, run))?;
        Ok(project)
    }

    /// Whether the run's folder no longer exists on the machine (it was deleted).
    fn folder_gone(&self, remote: &str) -> Result<bool> {
        let quoted = crate::compute::quote(remote);
        let answer = ssh(
            &self.host,
            &format!("test -e {quoted} && echo present || echo gone"),
        )?;
        Ok(answer.trim() == "gone")
    }

    /// The run's state after a fetch: its own exit code when the fetch worked; otherwise
    /// Slurm's end state (`slurm`) or, once its folder is confirmed gone, a lost run, both
    /// recorded so nothing waits on it; otherwise the fetch error, to try again later.
    fn settle(
        &self,
        root: &Path,
        run: &RunRecord,
        fetched: Result<()>,
        slurm: Option<RunState>,
    ) -> Result<RunState> {
        let error = match fetched {
            Ok(()) => return settle_fetched(root, run, slurm),
            Err(error) => error,
        };
        let gone = match (&run.remote_dir, slurm) {
            (_, Some(RunState::Finished(_))) => false,
            (Some(remote), _) => self.folder_gone(remote)?,
            (None, _) => false,
        };
        match after_failed_fetch(slurm, gone) {
            Some((code, why)) => {
                let line = format!(
                    "Assay could not bring this run's folder back from {}: {why}",
                    self.host
                );
                run.record_ended(root, &line, code)
            }
            None => Err(error),
        }
    }

    /// Bring a run's folder (log, metrics, exit code) back into the project.
    fn fetch(&self, root: &Path, run: &RunRecord) -> Result<()> {
        let Some(remote) = &run.remote_dir else {
            return Ok(());
        };
        rsync(&fetch_args(&self.host, remote, &run.dir(root)))
    }
}

impl Runner for SshRunner {
    fn launch(&self, root: &Path, run: &mut RunRecord) -> Result<()> {
        let project = self.push(root, run)?;
        let dir = relative_dir(run);
        let script = wrapped(run, &dir).replace('\'', "'\\''");
        let command = format!(
            // `setsid`: the run gets its own process group, so cancel can stop all of it.
            "cd {project} && mkdir -p {dir} && {}setsid nohup bash -c '{script}' > /dev/null 2>&1 < /dev/null &",
            self.setup_prefix()
        );
        ssh(&self.host, &command)?;
        run.remote_dir = Some(format!("{project}/{dir}"));
        Ok(())
    }

    fn refresh(&self, root: &Path, run: &RunRecord) -> Result<RunState> {
        let fetched = self.fetch(root, run);
        self.settle(root, run, fetched, None)
    }

    /// Stop the run's whole process group on the remote machine (python and everything
    /// else the script started, not only the wrapper shell) and record exit code 130.
    fn cancel(&self, root: &Path, run: &RunRecord) -> Result<()> {
        ssh(&self.host, &remote_cancel_script(run))?;
        self.fetch(root, run)
    }
}

/// The state of a run whose folder came back: its own exit code if it wrote one. A job
/// Slurm says has ended without writing one (cancelled, killed, or failed in its setup)
/// gets Slurm's exit code recorded, so it is not asked about again and stays known while
/// the machine is out of reach.
fn settle_fetched(root: &Path, run: &RunRecord, slurm: Option<RunState>) -> Result<RunState> {
    let local = run.local_state(root);
    match (local, slurm) {
        (RunState::Finished(code), _) => Ok(RunState::Finished(code)),
        (RunState::Running, Some(RunState::Finished(code))) => run.record_ended(
            root,
            "Assay recorded the exit code Slurm gave: the job ended without writing its own",
            code,
        ),
        (RunState::Running, _) => Ok(RunState::Running),
    }
}

/// What to record for a run whose folder could not be fetched: Slurm's exit code once
/// the job has ended, or [`record::NOT_LAUNCHED`] once its folder is gone with no end
/// known; `None` to try again later (a network hiccup, a VPN that is down).
fn after_failed_fetch(slurm: Option<RunState>, folder_gone: bool) -> Option<(i32, &'static str)> {
    match slurm {
        Some(RunState::Finished(code)) => Some((code, "Slurm says how the job ended")),
        _ if folder_gone => Some((record::NOT_LAUNCHED, "its folder there is gone")),
        _ => None,
    }
}

/// The job's state in the Slurm queue (`PENDING`, `RUNNING`, ...), empty once it left.
fn queue_state(output: &str) -> &str {
    let (queued, _) = output.split_once("@@sacct").unwrap_or((output, ""));
    queued.trim()
}

/// A Slurm job's state from `squeue` (empty once it left the queue) and, after the
/// `@@sacct` line, `sacct`'s `State|ExitCode` such as `FAILED|1:0`.
fn slurm_state(output: &str) -> RunState {
    let (queued, accounted) = output.split_once("@@sacct").unwrap_or((output, ""));
    if !queued.trim().is_empty() {
        return RunState::Running;
    }
    let mut fields = accounted.trim().split('|');
    let state = fields.next().unwrap_or_default();
    let exit = fields
        .next()
        .and_then(|code| code.split(':').next())
        .and_then(|code| code.parse::<i32>().ok());
    if state.starts_with("CANCELLED") {
        return RunState::Finished(130);
    }
    if matches!(state, "PENDING" | "RUNNING" | "CONFIGURING" | "COMPLETING") {
        return RunState::Running;
    }
    match (state, exit) {
        ("COMPLETED", _) => RunState::Finished(exit.unwrap_or(0)),
        (_, Some(code)) if code != 0 => RunState::Finished(code),
        // Ended without a code worth trusting (TIMEOUT, NODE_FAIL, OUT_OF_MEMORY, or
        // purged from accounting): it did not succeed.
        _ => RunState::Finished(-1),
    }
}

/// Signal every process group holding a process of `run`, never the cancelling shell's
/// own group, then record exit code 130 where the run writes its results.
fn remote_cancel_script(run: &RunRecord) -> String {
    let pattern = format!("RLAB_CARD={} RLAB_RUN={} ", run.card, run.run);
    let mut script = format!(
        "pids=$(pgrep -d, -f '{pattern}'); [ -n \"$pids\" ] || {{ echo 'no running process found for {}' >&2; exit 1; }}; \
         own=$(ps -o pgid= -p $$ | tr -d ' '); \
         for group in $(ps -o pgid= -p \"$pids\" | sort -u); do [ \"$group\" = \"$own\" ] || kill -TERM -- -\"$group\"; done",
        run.run
    );
    if let Some(remote) = &run.remote_dir {
        script.push_str(&format!(
            "; echo 130 > {}/exit_code",
            crate::compute::quote(remote)
        ));
    }
    script
}

impl SlurmRunner {
    pub fn new(name: &str, target: Target) -> Result<SlurmRunner> {
        Ok(SlurmRunner {
            remote: SshRunner::new(name, target.clone())?,
            target,
        })
    }

    /// The batch script: `#SBATCH` options from the target, then the wrapped run.
    fn batch_script(&self, project: &str, run: &RunRecord, dir: &str) -> String {
        let job = format!("{}-{}", run.card, run.run);
        let header = targets::sbatch_header(&self.target, &job, &format!("{dir}/slurm.txt"));
        format!(
            "{header}\ncd {project}\n{}\n{}\n",
            self.remote.setup_prefix(),
            wrapped(run, dir)
        )
    }
}

impl SlurmRunner {
    /// Submit the run's batch script, pushed with the project. Returns false when the
    /// cluster refused it only for the per-user job limit: it can be submitted later.
    fn submit(&self, run: &mut RunRecord) -> Result<bool> {
        let dir = relative_dir(run);
        let remote = run
            .remote_dir
            .clone()
            .ok_or_else(|| Error::Config(format!("{} was never copied to the cluster", run.run)))?;
        let project = remote
            .strip_suffix(&format!("/{dir}"))
            .unwrap_or(&remote)
            .to_string();
        let command = format!("cd {project} && sbatch --parsable {dir}/job.sbatch");
        let submitted = match ssh(&self.remote.host, &command) {
            Ok(output) => output,
            Err(error) if submit_limit_reached(&error.to_string()) => return Ok(false),
            Err(error) => return Err(error),
        };
        run.job_id = Some(
            submitted
                .trim()
                .split(';')
                .next()
                .unwrap_or_default()
                .to_string(),
        );
        Ok(true)
    }
}

/// Whether `sbatch` refused a job only because the account has as many jobs submitted as
/// its QOS or association allows (it would take the job later).
fn submit_limit_reached(error: &str) -> bool {
    const MARKERS: [&str; 4] = [
        "QOSMaxSubmitJobPerUserLimit",
        "AssocMaxSubmitJobLimit",
        "MaxSubmitJobs",
        "job submit limit",
    ];
    MARKERS.iter().any(|marker| error.contains(marker))
}

impl Runner for SlurmRunner {
    fn launch(&self, root: &Path, run: &mut RunRecord) -> Result<()> {
        let project = self.remote.project_dir(root);
        let dir = relative_dir(run);
        let script_path = run.dir(root).join("job.sbatch");
        let script = self.batch_script(&project, run, &dir);
        crate::util::fs::write_atomic(&script_path, script)?;
        self.remote.push(root, run)?;
        run.remote_dir = Some(format!("{project}/{dir}"));
        if !self.submit(run)? {
            run.save_queue_state(root, record::WAITING_TO_SUBMIT)?;
        }
        Ok(())
    }

    fn submit_waiting(&self, _root: &Path, run: &mut RunRecord) -> Result<bool> {
        self.submit(run)
    }

    /// A job that left the queue without writing an exit code was killed or never started.
    fn refresh(&self, root: &Path, run: &RunRecord) -> Result<RunState> {
        let fetched = self.remote.fetch(root, run);
        if fetched.is_ok()
            && let RunState::Finished(code) = run.local_state(root)
        {
            return Ok(RunState::Finished(code));
        }
        let Some(job) = &run.job_id else {
            return self.remote.settle(root, run, fetched, None);
        };
        // squeue fails ("Invalid job id specified") once Slurm has forgotten a job, so its
        // errors are dropped; sacct then says how the job ended.
        let script = format!(
            "squeue -h -j {job} -o %T 2>/dev/null; echo @@sacct; sacct -n -X -P -j {job} -o State,ExitCode 2>/dev/null | head -n 1"
        );
        let output = ssh(&self.remote.host, &script)?;
        run.save_queue_state(root, queue_state(&output))?;
        self.remote
            .settle(root, run, fetched, Some(slurm_state(&output)))
    }

    fn cancel(&self, _root: &Path, run: &RunRecord) -> Result<()> {
        let Some(job) = &run.job_id else {
            return Err(Error::Config(format!("{} has no Slurm job id", run.run)));
        };
        ssh(&self.remote.host, &format!("scancel {job}")).map(|_| ())
    }
}

pub fn ssh(host: &str, command: &str) -> Result<String> {
    let output = Command::new("ssh")
        .args(crate::util::ssh::shared_connection_options())
        .args(["-o", "BatchMode=yes", "--", host, command])
        .stdin(Stdio::null())
        .output()
        .map_err(Error::io("ssh"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Config(format!(
            "ssh {host} failed: {}",
            stderr.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Files Assay writes locally for a run and keeps as the truth: the remote copies are the
/// ones pushed before the job was submitted, so they lack the Slurm job id. Fetching them
/// back would overwrite the record and lose track of the job.
const LOCAL_RECORDS: [&str; 3] = ["run.json", "job.sbatch", record::QUEUE_STATE];

/// `rsync` arguments that copy the project to `host:project` for launching `run`. Other
/// runs' folders stay out: on the machine they hold the live output of jobs that may
/// still be running, and the local copies (fetched a while ago) are older. Copying them
/// replaced files under running jobs, which kept writing to the replaced ones.
fn push_args(root: &Path, host: &str, project: &str, run: &RunRecord) -> Vec<String> {
    let mut args = vec!["-az".to_string()];
    args.extend(
        SYNC_EXCLUDES
            .iter()
            .map(|exclude| format!("--exclude={exclude}")),
    );
    // rsync takes the first rule that matches: the launched run's folder first, then
    // every other run folder of every card.
    args.push(format!("--include=/{}/***", relative_dir(run)));
    args.push("--exclude=/research/experiments/*/runs/*".to_string());
    args.push(format!("{}/", root.display()));
    args.push(format!("{host}:{project}/"));
    args
}

/// `rsync` arguments that bring a run's remote folder back, leaving Assay's records alone.
fn fetch_args(host: &str, remote: &str, local: &Path) -> Vec<String> {
    let mut args = vec!["-az".to_string()];
    args.extend(
        LOCAL_RECORDS
            .iter()
            .map(|file| format!("--exclude=/{file}")),
    );
    args.push(format!("{host}:{remote}/"));
    args.push(format!("{}/", local.display()));
    args
}

fn rsync(args: &[String]) -> Result<()> {
    let status = Command::new("rsync")
        .args(["-e", &crate::util::ssh::rsync_shell()])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .map_err(Error::io("rsync"))?;
    if !status.success() {
        return Err(Error::Config(format!("rsync exited with {status}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_job_limit_is_told_apart_from_other_sbatch_errors() {
        let full = "ssh hpc failed: sbatch: error: Batch job submission failed: Job violates accounting/QOS policy (job submit limit, user's size and/or time limits)";
        assert!(submit_limit_reached(full));
        assert!(submit_limit_reached(
            "sbatch: error: QOSMaxSubmitJobPerUserLimit"
        ));
        assert!(!submit_limit_reached(
            "sbatch: error: Invalid partition name specified"
        ));
    }

    fn launched(card: &str, run: &str) -> RunRecord {
        RunRecord {
            run: run.to_string(),
            card: card.to_string(),
            kind: crate::types::RunKind::Full,
            target: "cluster".to_string(),
            started_ms: 0,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        }
    }

    /// Run rsync locally with `push_args`' filters into `dest`, and list what arrived.
    fn pushed(root: &Path, dest: &Path, run: &RunRecord) -> Vec<String> {
        let args = push_args(root, "unused", "unused", run);
        let filters: Vec<&String> = args.iter().filter(|arg| arg.starts_with("--")).collect();
        let status = std::process::Command::new("rsync")
            .arg("-a")
            .args(filters)
            .arg(format!("{}/", root.display()))
            .arg(format!("{}/", dest.display()))
            .status()
            .unwrap();
        assert!(status.success());
        let mut files: Vec<String> = walk(dest)
            .into_iter()
            .map(|path| path.strip_prefix(dest).unwrap().display().to_string())
            .collect();
        files.sort();
        files
    }

    fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(walk(&path));
            } else {
                found.push(path);
            }
        }
        found
    }

    #[test]
    fn a_push_copies_the_launched_run_but_never_other_runs_folders() {
        let project = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let root = project.path();
        for file in [
            "research/experiments/e0001/run.sh",
            "research/experiments/e0001/runs/r1/metrics.jsonl",
            "research/experiments/e0001/runs/r2/job.sbatch",
            "research/experiments/e0002/runs/r4/metrics.jsonl",
            "src/model.py",
        ] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        let files = pushed(root, dest.path(), &launched("e0001", "r2"));
        assert_eq!(
            files,
            [
                "research/experiments/e0001/run.sh",
                "research/experiments/e0001/runs/r2/job.sbatch",
                "src/model.py",
            ]
        );
    }

    fn slurm_run(root: &Path) -> RunRecord {
        let run = RunRecord {
            run: "r1".to_string(),
            card: "e0001".to_string(),
            kind: crate::types::RunKind::Full,
            target: "cluster".to_string(),
            started_ms: 0,
            job_id: Some("7".to_string()),
            remote_dir: Some("/x".to_string()),
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        run.save(root).unwrap();
        run
    }

    #[test]
    fn a_job_slurm_says_ended_without_an_exit_code_gets_slurms_code_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let run = slurm_run(dir.path());
        let state = settle_fetched(dir.path(), &run, Some(RunState::Finished(130))).unwrap();
        assert_eq!(state, RunState::Finished(130));
        assert_eq!(run.local_state(dir.path()), RunState::Finished(130));
    }

    #[test]
    fn a_runs_own_exit_code_wins_over_slurms() {
        let dir = tempfile::tempdir().unwrap();
        let run = slurm_run(dir.path());
        std::fs::write(run.dir(dir.path()).join("exit_code"), "0").unwrap();
        let state = settle_fetched(dir.path(), &run, Some(RunState::Finished(1))).unwrap();
        assert_eq!(state, RunState::Finished(0));
    }

    #[test]
    fn a_job_still_in_slurm_stays_running_with_nothing_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let run = slurm_run(dir.path());
        let state = settle_fetched(dir.path(), &run, Some(RunState::Running)).unwrap();
        assert_eq!(state, RunState::Running);
        assert!(!run.dir(dir.path()).join("exit_code").exists());
    }

    #[test]
    fn a_run_whose_folder_is_gone_is_recorded_with_slurms_end_or_as_lost() {
        assert_eq!(
            after_failed_fetch(Some(RunState::Finished(1)), true),
            Some((1, "Slurm says how the job ended"))
        );
        assert_eq!(
            after_failed_fetch(Some(RunState::Running), true).map(|(code, _)| code),
            Some(record::NOT_LAUNCHED)
        );
        assert_eq!(
            after_failed_fetch(None, true).map(|(code, _)| code),
            Some(record::NOT_LAUNCHED)
        );
    }

    #[test]
    fn a_fetch_that_fails_while_the_folder_is_there_is_tried_again() {
        assert_eq!(after_failed_fetch(Some(RunState::Running), false), None);
        assert_eq!(after_failed_fetch(None, false), None);
    }

    #[test]
    fn a_run_recorded_as_ended_says_why_in_its_log() {
        let dir = tempfile::tempdir().unwrap();
        let run = RunRecord {
            run: "r3".to_string(),
            card: "e0001".to_string(),
            kind: crate::types::RunKind::Full,
            target: "cluster".to_string(),
            started_ms: 0,
            job_id: Some("9".to_string()),
            remote_dir: Some("/gone".to_string()),
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        run.save(dir.path()).unwrap();
        let state = run
            .record_ended(dir.path(), "its folder there is gone", 1)
            .unwrap();
        assert_eq!(state, RunState::Finished(1));
        assert_eq!(run.local_state(dir.path()), RunState::Finished(1));
        let log = std::fs::read_to_string(run.dir(dir.path()).join("log.txt")).unwrap();
        assert!(log.contains("its folder there is gone"), "{log}");
    }

    #[test]
    fn the_queue_state_is_squeues_answer_and_empty_once_the_job_left() {
        assert_eq!(queue_state("PENDING\n@@sacct\n"), "PENDING");
        assert_eq!(queue_state("@@sacct\nCOMPLETED|0:0\n"), "");
    }

    #[test]
    fn a_pending_job_is_remembered_as_waiting_until_it_starts() {
        let dir = tempfile::tempdir().unwrap();
        let run = RunRecord {
            run: "r1".to_string(),
            card: "e0001".to_string(),
            kind: crate::types::RunKind::Full,
            target: "cluster".to_string(),
            started_ms: 0,
            job_id: Some("7".to_string()),
            remote_dir: Some("/x".to_string()),
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        run.save(dir.path()).unwrap();
        run.save_queue_state(dir.path(), "PENDING").unwrap();
        assert!(run.waiting_in_queue(dir.path()));
        run.save_queue_state(dir.path(), "RUNNING").unwrap();
        assert!(!run.waiting_in_queue(dir.path()));
        run.save_queue_state(dir.path(), "").unwrap();
        run.save_queue_state(dir.path(), "").unwrap();
        assert!(!run.waiting_in_queue(dir.path()));
    }
    use crate::types::{RunKind, TargetKind};

    #[test]
    fn a_job_slurm_has_forgotten_ends_with_what_accounting_says() {
        assert_eq!(
            slurm_state("RUNNING\n@@sacct\nRUNNING|0:0\n"),
            RunState::Running
        );
        assert_eq!(slurm_state("@@sacct\nFAILED|1:0\n"), RunState::Finished(1));
        assert_eq!(
            slurm_state("@@sacct\nCOMPLETED|0:0\n"),
            RunState::Finished(0)
        );
        assert_eq!(
            slurm_state("@@sacct\nCANCELLED by 1234567|0:15\n"),
            RunState::Finished(130)
        );
        assert_eq!(
            slurm_state("@@sacct\nTIMEOUT|0:0\n"),
            RunState::Finished(-1)
        );
        // Gone from the queue and from accounting.
        assert_eq!(slurm_state("@@sacct\n"), RunState::Finished(-1));
    }

    /// The script the cluster runs, run here: it must stop the whole run, children
    /// included, and record exit code 130.
    #[cfg(unix)]
    #[test]
    fn remote_cancel_stops_the_run_and_its_children() {
        let dir = tempfile::tempdir().unwrap();
        let marker = format!("rlab_remote_child_{}", std::process::id());
        let card = format!("e{}", std::process::id());
        // Started the way launch starts a run: its own session, the run's name in the
        // wrapper's command line, a child without it.
        let wrapper =
            format!("RLAB_CARD={card} RLAB_RUN=r2 ; bash -c 'exec -a {marker} sleep 300' & wait");
        let mut launched = std::process::Command::new("setsid")
            .args(["bash", "-c", &wrapper])
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let running = || {
            Command::new("pgrep")
                .args(["-f", &marker])
                .status()
                .unwrap()
                .success()
        };
        let started = std::time::Instant::now();
        while !running() && started.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(running(), "the run's child never started");
        let record = format!(
            r#"{{"run":"r2","card":"{card}","kind":"full","target":"lab","started_ms":0}}"#
        );
        let mut run: RunRecord = serde_json::from_str(&record).unwrap();
        run.remote_dir = Some(dir.path().display().to_string());
        let status = Command::new("bash")
            .args(["-c", &remote_cancel_script(&run)])
            .status()
            .unwrap();
        assert!(status.success());
        let stopped = std::time::Instant::now();
        while running() && stopped.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!running(), "cancel left the run's child running");
        launched.wait().unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("exit_code"))
                .unwrap()
                .trim(),
            "130"
        );
    }

    #[test]
    fn fetching_a_run_keeps_the_local_record_with_its_job_id() {
        let dir = tempfile::tempdir().unwrap();
        let (remote, local) = (dir.path().join("remote"), dir.path().join("local"));
        std::fs::create_dir_all(&remote).unwrap();
        std::fs::create_dir_all(&local).unwrap();
        std::fs::write(remote.join("run.json"), r#"{"job_id":null}"#).unwrap();
        std::fs::write(remote.join("exit_code"), "0").unwrap();
        std::fs::write(local.join("run.json"), r#"{"job_id":"797791"}"#).unwrap();
        let mut args = fetch_args("host", &remote.display().to_string(), &local);
        // Run the same rules on local folders: only the `host:` prefix differs.
        let source = args.len() - 2;
        args[source] = args[source].trim_start_matches("host:").to_string();
        rsync(&args).unwrap();
        assert_eq!(
            std::fs::read_to_string(local.join("exit_code")).unwrap(),
            "0"
        );
        assert_eq!(
            std::fs::read_to_string(local.join("run.json")).unwrap(),
            r#"{"job_id":"797791"}"#
        );
    }

    #[test]
    fn slurm_batch_script_has_options_setup_and_the_run() {
        let target = Target {
            kind: TargetKind::Slurm,
            host: Some("login".into()),
            workdir: Some("/work/me".into()),
            env_setup: Some("module load cuda".into()),
            gres: Some("gpu:1".into()),
            ..Target::default()
        };
        let runner = SlurmRunner::new("hpc", target).unwrap();
        let run = RunRecord {
            run: "r1".into(),
            card: "e1".into(),
            kind: RunKind::Full,
            target: "hpc".into(),
            started_ms: 0,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        let script = runner.batch_script("/work/me/proj", &run, "research/experiments/e1/runs/r1");
        assert!(script.starts_with("#!/bin/bash"));
        assert!(script.contains("#SBATCH --gres=gpu:1"));
        assert!(script.contains("module load cuda"));
        assert!(script.contains("RLAB_RUN=r1"));
    }

    #[test]
    fn ssh_target_without_host_is_refused() {
        let target = Target {
            kind: TargetKind::Ssh,
            ..Target::default()
        };
        assert!(SshRunner::new("box", target).is_err());
    }
}
