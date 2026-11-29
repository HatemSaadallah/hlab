//! The research commands agents call: runs, metrics, data checks, memory estimates,
//! environment capture and targets. Every command prints plain text for the agent and
//! returns `Err` with a message the agent can act on.

use std::path::{Path, PathBuf};

use rlab_core::runs::metrics::{self, Agg};
use rlab_core::runs::vram::{Method, Plan};
use rlab_core::runs::{record, runner, targets};
use rlab_core::types::{RunKind, RunState};

pub type Outcome = Result<String, String>;

fn text<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

/// What a Hugging Face run asks for: its hardware, its hours, and the researcher's
/// approval of its cost.
#[derive(Debug, Default)]
pub struct HfChoice {
    pub flavor: Option<String>,
    pub max_hours: Option<f64>,
    pub approved: bool,
}

pub fn run(root: &Path, card: &str, target: &str, smoke: bool, hf: HfChoice) -> Outcome {
    let kind = if smoke { RunKind::Smoke } else { RunKind::Full };
    let mut chosen = rlab_core::runs::targets::find(root, target).map_err(text)?;
    if chosen.kind == rlab_core::types::TargetKind::Hf {
        chosen.flavor = hf.flavor.or(chosen.flavor);
        chosen.max_hours = hf.max_hours.or(chosen.max_hours);
        chosen.approved = hf.approved;
    } else if hf.flavor.is_some() || hf.max_hours.is_some() || hf.approved {
        return Err("--flavor, --max-hours and --approved are for `--target hf` only".to_string());
    }
    if kind == RunKind::Full {
        crate::review::before_full_run(root, card)?;
    }
    let run = runner::start_on(root, card, target, chosen, kind).map_err(text)?;
    if run.waiting_to_submit(root) {
        return Ok(format!(
            "Created {} ({kind:?}) on {target}, but the cluster's per-user job limit is reached, \
             so it is waiting to be submitted. Assay submits it as soon as a job slot frees and the \
             studio tells you when it ends: end your turn instead of waiting or reporting a block.",
            run.run
        ));
    }
    let job = match (run.job_id, target) {
        (Some(id), rlab_core::runs::targets::HF) => format!(" (Hugging Face job {id})"),
        (Some(id), _) => format!(" (Slurm job {id})"),
        (None, _) => String::new(),
    };
    let warning = rlab_core::runs::budget::usage(root, card)
        .ok()
        .and_then(|usage| usage.warning())
        .map(|line| format!("\n{line}"))
        .unwrap_or_default();
    Ok(format!(
        "Started {} ({kind:?}) on {target}{job}. It runs detached; check it with `rlab runs {card}` \
         and `rlab logs {card} {}`. Do not wait in a loop: the studio tells you when it ends.{warning}",
        run.run, run.run
    ))
}

pub fn runs(root: &Path, card: &str) -> Outcome {
    let records = record::list(root, card).map_err(text)?;
    if records.is_empty() {
        return Ok(format!("{card} has no runs."));
    }
    let lines: Vec<String> = records
        .iter()
        .map(|run| {
            let state = match runner::refresh(root, run) {
                Ok(RunState::Running) => "running".to_string(),
                Ok(RunState::Finished(code)) => format!("exit {code}"),
                Err(err) => format!("unknown ({err})"),
            };
            format!("{}  {:?}  {}  {state}", run.run, run.kind, run.target)
        })
        .collect();
    Ok(lines.join("\n"))
}

pub fn logs(root: &Path, card: &str, run: &str, lines: usize) -> Outcome {
    let path = record::run_dir(root, card, run).join("log.txt");
    let log = std::fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    let tail: Vec<&str> = log.lines().rev().take(lines).collect();
    Ok(tail.into_iter().rev().collect::<Vec<_>>().join("\n"))
}

pub fn cancel(root: &Path, card: &str, run: &str) -> Outcome {
    let record = record::list(root, card)
        .map_err(text)?
        .into_iter()
        .find(|record| record.run == run)
        .ok_or_else(|| format!("{card} has no run {run}"))?;
    runner::cancel(root, &record).map_err(text)?;
    Ok(format!("Cancelled {run}."))
}

fn metrics_path(root: &Path, card: &str, run: &str) -> PathBuf {
    record::run_dir(root, card, run).join("metrics.jsonl")
}

pub fn summary(root: &Path, card: &str, run: &str) -> Outcome {
    let rows = metrics::read(&metrics_path(root, card, run)).map_err(text)?;
    let lines: Vec<String> = metrics::summary(&rows)
        .into_iter()
        .map(|(key, (last, min, max, count))| {
            format!("{key}: last {last:.6}  min {min:.6}  max {max:.6}  ({count} rows)")
        })
        .collect();
    Ok(lines.join("\n"))
}

/// One value per successful full run of the card (one run per seed).
fn per_run_values(root: &Path, card: &str, metric: &str, agg: Agg) -> Result<Vec<f64>, String> {
    let mut values = Vec::new();
    for run in record::list(root, card).map_err(text)? {
        if run.kind != RunKind::Full || run.local_state(root) != RunState::Finished(0) {
            continue;
        }
        let rows = metrics::read(&run.dir(root).join("metrics.jsonl")).map_err(text)?;
        if let Some(value) = metrics::aggregate(&metrics::series(&rows, metric), agg) {
            values.push(value);
        }
    }
    Ok(values)
}

fn describe(values: &[f64]) -> String {
    let ci = metrics::bootstrap_ci(values, 2000)
        .map(|(low, high)| format!(", 95% CI [{low:.6}, {high:.6}]"))
        .unwrap_or_else(|| ", CI needs at least 2 runs".to_string());
    format!(
        "mean {:.6} ± {:.6} (std, n={}){ci}",
        metrics::mean(values),
        metrics::std_dev(values),
        values.len()
    )
}

pub fn ci(root: &Path, card: &str, metric: &str, agg: Agg) -> Outcome {
    let values = per_run_values(root, card, metric, agg)?;
    if values.is_empty() {
        return Err(format!("no successful full run of {card} logged {metric}"));
    }
    Ok(format!(
        "{card} {metric} ({agg:?} per run): {}",
        describe(&values)
    ))
}

/// Mean ± std per child of a sweep.
pub fn aggregate(root: &Path, sweep: &str, metric: &str, agg: Agg) -> Outcome {
    let project = rlab_core::project::Project::load(root).map_err(text)?;
    let mut lines = Vec::new();
    for child in project
        .cards
        .iter()
        .filter(|card| card.meta.parent.as_deref() == Some(sweep))
    {
        let values = per_run_values(root, &child.meta.id, metric, agg)?;
        let line = if values.is_empty() {
            "no successful runs".to_string()
        } else {
            describe(&values)
        };
        lines.push(format!("{} ({}): {line}", child.meta.id, child.meta.title));
    }
    if lines.is_empty() {
        return Err(format!("{sweep} has no child cards"));
    }
    Ok(lines.join("\n"))
}

pub fn data_hash(paths: &[PathBuf]) -> Outcome {
    let mut lines = Vec::new();
    for (path, rows) in rlab_core::data::checks::row_counts(paths).map_err(text)? {
        let hash = rlab_core::util::hash::file_sha256(&path).map_err(text)?;
        lines.push(format!(
            "{}  sha256 {hash}  {rows} distinct rows",
            path.display()
        ));
    }
    Ok(lines.join("\n"))
}

/// Fails when splits share more than one row (one shared header line is allowed).
pub fn split_check(paths: &[PathBuf]) -> Outcome {
    let overlaps = rlab_core::data::checks::split_overlap(paths).map_err(text)?;
    let lines: Vec<String> = overlaps
        .iter()
        .map(|(a, b, shared)| format!("{} ∩ {}: {shared} shared rows", a.display(), b.display()))
        .collect();
    if overlaps.iter().any(|(_, _, shared)| *shared > 1) {
        return Err(format!(
            "splits overlap (possible leakage):\n{}",
            lines.join("\n")
        ));
    }
    Ok(lines.join("\n"))
}

pub struct VramArgs {
    pub params: f64,
    pub method: Method,
    pub batch: f64,
    pub seq_len: f64,
    pub gpu_gb: f64,
    pub no_checkpointing: bool,
}

pub fn vram(args: &VramArgs) -> Outcome {
    let (hidden, layers) = Plan::guess_shape(args.params);
    let plan = Plan {
        params: args.params,
        method: args.method,
        batch: args.batch,
        seq_len: args.seq_len,
        hidden,
        layers,
        gradient_checkpointing: !args.no_checkpointing,
    };
    let estimate = plan.estimate();
    let verdict = if estimate.fits(args.gpu_gb) {
        "fits"
    } else {
        "does NOT fit"
    };
    Ok(format!(
        "weights {:.2} GB + trainable state {:.2} GB + activations {:.2} GB + overhead {:.2} GB = {:.2} GB\n\
         {verdict} in {} GB with 10% headroom (estimate; confirm with a smoke run)",
        estimate.weights_gb,
        estimate.trainable_gb,
        estimate.activations_gb,
        estimate.overhead_gb,
        estimate.total_gb(),
        args.gpu_gb
    ))
}

pub fn env(root: &Path) -> Outcome {
    serde_json::to_string_pretty(&rlab_core::runs::env::capture(root)).map_err(text)
}

pub fn targets_list(root: &Path) -> Outcome {
    let all = targets::load_for(root).map_err(text)?;
    let lines: Vec<String> = all
        .iter()
        .map(|(name, target)| {
            format!(
                "{name}: {:?} {}",
                target.kind,
                target.host.clone().unwrap_or_default()
            )
        })
        .collect();
    Ok(lines.join("\n"))
}

/// Check that a target is usable: SSH works, the workdir exists, and the tools are there.
pub fn targets_test(root: &Path, name: &str) -> Outcome {
    let target = targets::find(root, name).map_err(text)?;
    if target.kind == rlab_core::types::TargetKind::Local {
        return Ok("local: nothing to test".to_string());
    }
    let host = target.host(name).map_err(text)?;
    let workdir = target.workdir(name).map_err(text)?;
    let setup = target
        .env_setup
        .as_deref()
        .map(|setup| format!("{setup}; "))
        .unwrap_or_default();
    let mut probe = format!(
        "{setup}mkdir -p {workdir} && echo workdir ok; command -v rsync >/dev/null && echo rsync ok; command -v uv >/dev/null && echo uv ok || echo uv missing"
    );
    if target.kind == rlab_core::types::TargetKind::Slurm {
        probe.push_str("; command -v sbatch >/dev/null && echo sbatch ok || echo sbatch missing");
    }
    let output = runner::ssh(host, &probe).map_err(text)?;
    Ok(format!("{name} ({host}):\n{}", output.trim()))
}

pub fn budget_show(root: &Path, card: &str) -> Outcome {
    let usage = rlab_core::runs::budget::usage(root, card).map_err(text)?;
    let budget = usage
        .budget_hours
        .map_or("no budget set".to_string(), |hours| {
            format!("budget {hours:.2} GPU-hours")
        });
    Ok(format!(
        "{card}: {:.2} GPU-hours used, {budget}",
        usage.used_hours
    ))
}

pub fn budget_set(root: &Path, card: &str, hours: f64) -> Outcome {
    rlab_core::runs::budget::set(root, card, hours).map_err(text)?;
    Ok(format!("{card}: budget set to {hours:.2} GPU-hours"))
}

/// Write the project's claims, checked again now, for the write-up.
pub fn export_claims(root: &Path, format: &str, out: Option<&Path>) -> Outcome {
    use rlab_core::workflow::claims_export;
    let project = rlab_core::project::Project::load(root).map_err(text)?;
    let claims = claims_export::collect(root, &project).map_err(text)?;
    let content = match format {
        "tex" => claims_export::tex(&claims),
        "json" => claims_export::json(&claims),
        other => return Err(format!("unknown format `{other}`: use tex or json")),
    };
    let failing = claims.iter().filter(|claim| !claim.holds).count();
    let Some(path) = out else {
        return Ok(content);
    };
    std::fs::write(path, &content)
        .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    let mut summary = format!("Wrote {} claims to {}.", claims.len(), path.display());
    if failing > 0 {
        summary.push_str(&format!(
            " {failing} no longer hold and print ?? until fixed."
        ));
    }
    Ok(summary)
}
