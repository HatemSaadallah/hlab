//! Runs on Hugging Face Jobs, through Hugging Face's own `hf` tool. The project syncs to a
//! private storage bucket of the researcher's (other runs' folders stay out, as on a
//! cluster); the job mounts the bucket, runs the card's `run.sh` with the usual wrapper,
//! and writes its log, metrics and exit code into the run's folder there, which Assay
//! syncs back. Spending follows the researcher's rules: a hard job timeout keeps every run
//! under the stop amount, and a run that could cost more than the ask amount needs
//! `--approved`, given only after asking the researcher.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{Runner, relative_dir, wrapped};
use crate::error::{Error, Result};
use crate::project::settings::HfRules;
use crate::runs::record::{self, RunRecord};
use crate::runs::targets::Target;
use crate::types::RunState;

/// The image jobs run in: Debian with Python 3.12 and uv, as Hugging Face's own uv jobs use.
pub const DEFAULT_IMAGE: &str = "ghcr.io/astral-sh/uv:python3.12-bookworm";
/// Where the bucket is mounted inside the job.
const MOUNT: &str = "/work";

/// What a run may spend: its GPU's price, the hours it may run, and so its most it can cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Budget {
    pub usd_per_hour: f64,
    pub hours: f64,
}

impl Budget {
    pub fn most_usd(&self) -> f64 {
        self.usd_per_hour * self.hours
    }
}

/// The hours a run may take: what was asked for, never past the stop amount. A run that
/// could cost more than the ask amount needs the researcher's approval.
pub fn budget(
    usd_per_hour: f64,
    asked_hours: Option<f64>,
    rules: &HfRules,
    approved: bool,
    flavor: &str,
) -> Result<Budget> {
    if usd_per_hour <= 0.0 {
        return Err(Error::Config(format!(
            "{flavor} has no price; pick a GPU from `hf jobs hardware`"
        )));
    }
    let cap_hours = rules.stop_at_usd / usd_per_hour;
    let hours = asked_hours.map_or(cap_hours, |hours| hours.min(cap_hours));
    let budget = Budget {
        usd_per_hour,
        hours,
    };
    if budget.most_usd() > rules.ask_above_usd + 1e-9 && !approved {
        return Err(Error::Config(format!(
            "This run may cost up to ${most:.2} ({hours:.1} h on {flavor} at ${usd_per_hour:.2}/h), \
             above the researcher's rule to ask first above ${ask:.2}. Ask the researcher with \
             ask_user, giving the GPU, the hours and the cost, and run again with --approved if \
             they agree, or pass a smaller --max-hours.",
            most = budget.most_usd(),
            ask = rules.ask_above_usd,
        )));
    }
    Ok(budget)
}

/// The exit code for a job that ended without writing one, from its final stage.
pub fn stage_exit_code(stage: &str) -> Option<i32> {
    match stage {
        "COMPLETED" => Some(0),
        "CANCELED" => Some(super::CANCELLED),
        "ERROR" | "DELETED" => Some(1),
        _ => None,
    }
}

pub struct HfRunner {
    hf: PathBuf,
    flavor: String,
    image: String,
    max_hours: Option<f64>,
    approved: bool,
    rules: HfRules,
}

/// The `hf` program, or why it cannot be used.
fn hf_program() -> Result<PathBuf> {
    let path_list = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path_list)
        .map(|dir| dir.join("hf"))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            Error::Config(
                "Hugging Face's `hf` tool is not installed; install it with `uv tool install huggingface_hub` and sign in with `hf auth login`".to_string(),
            )
        })
}

impl HfRunner {
    pub fn new(target: &Target) -> Result<HfRunner> {
        let rules = crate::project::settings::load_prefs().hugging_face;
        Ok(HfRunner {
            hf: hf_program()?,
            flavor: target
                .flavor
                .clone()
                .unwrap_or_else(|| rules.default_flavor.clone()),
            image: target
                .image
                .clone()
                .unwrap_or_else(|| DEFAULT_IMAGE.to_string()),
            max_hours: target.max_hours,
            approved: target.approved,
            rules,
        })
    }

    fn hf(&self, args: &[String]) -> Result<String> {
        let output = Command::new(&self.hf)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(Error::io("hf"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(Error::Config(format!(
                "hf {}: {}",
                args.first().map_or("", String::as_str),
                stderr.trim()
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn price(&self) -> Result<f64> {
        let compute = crate::compute::hf_jobs::hardware_list()?;
        compute
            .iter()
            .find(|item| item.name == self.flavor)
            .map(|item| item.usd_per_hour)
            .ok_or_else(|| {
                Error::Config(format!(
                    "Hugging Face has no hardware called {}",
                    self.flavor
                ))
            })
    }
}

/// `owner/assay-<project>`: one private bucket per project.
pub fn bucket_name(owner: &str, root: &Path) -> String {
    let package = crate::project::scaffold::package_name(root).replace('_', "-");
    format!("{owner}/assay-{package}")
}

/// `hf sync` arguments that copy the project into the bucket, without environments, git,
/// rlab's own state, or any run folder (each job writes its own).
pub fn push_args(root: &Path, bucket: &str) -> Vec<String> {
    let mut args = vec![
        "sync".to_string(),
        format!("{}/", root.display()),
        format!("hf://buckets/{bucket}/project"),
    ];
    for pattern in [
        ".venv/**",
        "artifacts/**",
        ".git/**",
        "**/__pycache__/**",
        ".rlab/state/**",
        "research/experiments/*/runs/**",
    ] {
        args.push("--exclude".to_string());
        args.push(pattern.to_string());
    }
    args
}

/// `hf jobs run` arguments for `run` in `bucket` on `flavor`, stopped after `hours`.
pub fn job_args(
    run: &RunRecord,
    bucket: &str,
    flavor: &str,
    image: &str,
    hours: f64,
) -> Vec<String> {
    let dir = relative_dir(run);
    let script = format!("mkdir -p {dir} && {}", wrapped(run, &dir));
    let seconds = (hours * 3600.0).floor().max(60.0) as u64;
    let mut args: Vec<String> = [
        "jobs", "run", "--detach", "--format", "quiet", "--flavor", flavor,
    ]
    .iter()
    .map(|part| (*part).to_string())
    .collect();
    args.extend([
        "--timeout".to_string(),
        format!("{seconds}s"),
        "--secrets".to_string(),
        "HF_TOKEN".to_string(),
        "-e".to_string(),
        "UV_PROJECT_ENVIRONMENT=/tmp/venv".to_string(),
        "-e".to_string(),
        "UV_CACHE_DIR=/tmp/uv-cache".to_string(),
        "--label".to_string(),
        format!("rlab_card={}", run.card),
        "--label".to_string(),
        format!("rlab_run={}", run.run),
        "--label".to_string(),
        format!("name={}-{}", run.card, run.run),
        "-v".to_string(),
        format!("hf://buckets/{bucket}:{MOUNT}:rw"),
        image.to_string(),
        "bash".to_string(),
        "-c".to_string(),
        format!("cd {MOUNT}/project && {script}"),
    ]);
    args
}

/// `hf sync` arguments that bring a run's folder back, leaving rlab's own records alone.
pub fn fetch_args(remote: &str, local: &Path) -> Vec<String> {
    let mut args = vec![
        "sync".to_string(),
        remote.to_string(),
        format!("{}/", local.display()),
    ];
    for file in ["run.json", record::QUEUE_STATE] {
        args.push("--exclude".to_string());
        args.push(file.to_string());
    }
    args
}

impl Runner for HfRunner {
    fn launch(&self, root: &Path, run: &mut RunRecord) -> Result<()> {
        let price = self.price()?;
        let budget = budget(
            price,
            self.max_hours,
            &self.rules,
            self.approved,
            &self.flavor,
        )?;
        let owner = crate::compute::hf_jobs::username()?;
        let bucket = bucket_name(&owner, root);
        self.hf(&[
            "buckets".into(),
            "create".into(),
            bucket.clone(),
            "--private".into(),
            "--exist-ok".into(),
        ])?;
        self.hf(&push_args(root, &bucket))?;
        let output = self.hf(&job_args(
            run,
            &bucket,
            &self.flavor,
            &self.image,
            budget.hours,
        ))?;
        let job = output
            .lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty())
            .ok_or_else(|| Error::Config("hf jobs run printed no job id".to_string()))?;
        run.job_id = Some(job.to_string());
        run.remote_dir = Some(format!(
            "hf://buckets/{bucket}/project/{}",
            relative_dir(run)
        ));
        let note = format!(
            "Assay started Hugging Face job {job} on {} for at most {:.1} h (at most ${:.2}).\n",
            self.flavor,
            budget.hours,
            budget.most_usd()
        );
        crate::util::fs::write_atomic(&run.dir(root).join("hf_job.txt"), note)
    }

    fn refresh(&self, root: &Path, run: &RunRecord) -> Result<RunState> {
        if let Some(remote) = &run.remote_dir {
            // The folder appears in the bucket only once the job starts writing.
            let _ = self.hf(&fetch_args(remote, &run.dir(root)));
        }
        if let RunState::Finished(code) = run.local_state(root) {
            return Ok(RunState::Finished(code));
        }
        let Some(job) = &run.job_id else {
            return Ok(RunState::Running);
        };
        let inspected = self.hf(&[
            "jobs".into(),
            "inspect".into(),
            job.clone(),
            "--format".into(),
            "json".into(),
        ])?;
        let value: serde_json::Value =
            serde_json::from_str(inspected.trim()).map_err(|source| Error::Json {
                path: "hf jobs inspect".into(),
                source,
            })?;
        let info = value
            .as_array()
            .and_then(|items| items.first())
            .unwrap_or(&value);
        let stage = info["status"]["stage"].as_str().unwrap_or_default();
        match stage_exit_code(stage) {
            Some(code) => run.record_ended(
                root,
                &format!("Hugging Face reports the job ended: {stage}"),
                code,
            ),
            None => Ok(RunState::Running),
        }
    }

    fn cancel(&self, root: &Path, run: &RunRecord) -> Result<()> {
        let Some(job) = &run.job_id else {
            return Err(Error::Config(format!(
                "{} has no Hugging Face job",
                run.run
            )));
        };
        self.hf(&["jobs".into(), "cancel".into(), job.clone()])?;
        run.record_ended(
            root,
            "Assay cancelled the Hugging Face job",
            super::CANCELLED,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> HfRules {
        HfRules {
            default_flavor: "a10g-small".to_string(),
            ask_above_usd: 10.0,
            stop_at_usd: 25.0,
        }
    }

    #[test]
    fn a_run_is_capped_at_the_stop_amount() {
        let budget = budget(2.5, None, &rules(), true, "a100-large").unwrap();
        assert_eq!(budget.hours, 10.0);
        assert_eq!(budget.most_usd(), 25.0);
        let asked = budget_hours(1.0, Some(40.0));
        assert_eq!(asked, 25.0, "never past the stop amount");
    }

    fn budget_hours(price: f64, hours: Option<f64>) -> f64 {
        budget(price, hours, &rules(), true, "x").unwrap().hours
    }

    #[test]
    fn a_run_that_may_cost_more_than_the_ask_amount_needs_approval() {
        let refused = budget(1.0, Some(12.0), &rules(), false, "a10g-small")
            .unwrap_err()
            .to_string();
        assert!(refused.contains("up to $12.00"), "{refused}");
        assert!(refused.contains("--approved"), "{refused}");
        assert!(budget(1.0, Some(8.0), &rules(), false, "a10g-small").is_ok());
        assert!(budget(1.0, Some(12.0), &rules(), true, "a10g-small").is_ok());
    }

    #[test]
    fn a_job_mounts_the_bucket_runs_the_wrapper_and_carries_its_labels() {
        let run = RunRecord {
            run: "r12".to_string(),
            card: "r0013".to_string(),
            kind: crate::types::RunKind::Full,
            target: "hf".to_string(),
            started_ms: 0,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        let args = job_args(&run, "sam/assay-lpl", "a10g-small", DEFAULT_IMAGE, 2.5).join(" ");
        assert!(args.contains("--flavor a10g-small"), "{args}");
        assert!(args.contains("--timeout 9000s"), "{args}");
        assert!(
            args.contains("-v hf://buckets/sam/assay-lpl:/work:rw"),
            "{args}"
        );
        assert!(args.contains("--label rlab_card=r0013"), "{args}");
        assert!(
            args.contains("cd /work/project && mkdir -p research/experiments/r0013/runs/r12"),
            "{args}"
        );
        assert!(
            args.contains("echo $? > research/experiments/r0013/runs/r12/exit_code"),
            "{args}"
        );
    }

    #[test]
    fn the_project_push_leaves_out_run_folders_and_environments() {
        let args = push_args(Path::new("/p/lpl"), "sam/assay-lpl").join(" ");
        assert!(
            args.starts_with("sync /p/lpl/ hf://buckets/sam/assay-lpl/project"),
            "{args}"
        );
        assert!(
            args.contains("--exclude research/experiments/*/runs/**"),
            "{args}"
        );
        assert!(args.contains("--exclude .venv/**"), "{args}");
    }

    #[test]
    fn a_job_that_ended_without_an_exit_code_gets_one_from_its_stage() {
        assert_eq!(stage_exit_code("COMPLETED"), Some(0));
        assert_eq!(stage_exit_code("CANCELED"), Some(130));
        assert_eq!(stage_exit_code("ERROR"), Some(1));
        assert_eq!(stage_exit_code("RUNNING"), None);
    }

    #[test]
    fn each_project_has_its_own_bucket() {
        assert_eq!(
            bucket_name("sam", Path::new("/data/lpl_study")),
            "sam/assay-lpl-study"
        );
    }
}
