//! A reproducibility package: one archive that answers "how was this number produced".
//! It holds the project's tracked files as they are now, every run's records and outputs
//! (without model weights or very large files), the checked claims as LaTeX and JSON, and
//! a REPRODUCIBILITY.md written from the records: the commit, the environments runs
//! recorded, each run's fingerprint, each claim's state, and a checklist those records
//! can answer.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Error, Result};
use crate::project::Project;
use crate::runs::fingerprint::{self, Verdict};
use crate::runs::record::{self, RunRecord};
use crate::workflow::claims_export::{self, ExportedClaim};

/// Files larger than this stay out, like model weights (see the automatic commits).
const LARGE_BYTES: u64 = 20 * 1024 * 1024;
const WEIGHTS: [&str; 4] = [".pt", ".pth", ".ckpt", ".safetensors"];

/// What one run contributes to the report.
#[derive(Debug, Clone, PartialEq)]
pub struct RunLine {
    pub card: String,
    pub run: String,
    pub target: String,
    pub state: String,
    pub code: String,
    pub fingerprint: String,
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn kept(path: &Path) -> bool {
    let name = path.to_string_lossy().to_lowercase();
    let weights = WEIGHTS.iter().any(|ext| name.ends_with(ext));
    let large = std::fs::metadata(path).is_ok_and(|meta| meta.len() > LARGE_BYTES);
    !weights && !large
}

fn run_line(root: &Path, run: &RunRecord) -> Result<RunLine> {
    let state = match run.local_state(root) {
        crate::types::RunState::Finished(code) => format!("exit {code}"),
        crate::types::RunState::Running => "running".to_string(),
    };
    let fingerprint = match fingerprint::verify(root, run)? {
        Verdict::Intact => "intact".to_string(),
        Verdict::Missing => "not recorded".to_string(),
        Verdict::Changed(files) => format!("CHANGED: {}", files.join(", ")),
    };
    let rev = run.environment["git_rev"].as_str().unwrap_or("unknown");
    let dirty = run.environment["git_dirty"].as_bool() == Some(true);
    Ok(RunLine {
        card: run.card.clone(),
        run: run.run.clone(),
        target: run.target.clone(),
        state,
        code: format!(
            "{}{}",
            &rev[..rev.len().min(7)],
            if dirty { " + uncommitted changes" } else { "" }
        ),
        fingerprint,
    })
}

/// The report's text, from the project's records.
pub fn report(
    project_name: &str,
    commit: &str,
    runs: &[RunLine],
    claims: &[ExportedClaim],
    gpus: &[String],
    locked: bool,
) -> String {
    let mut text = format!(
        "# Reproducibility: {project_name}\n\nWritten by hlab from the project's records.\n\n"
    );
    let _ = writeln!(
        text,
        "- **Code:** commit `{commit}` (the tracked files in this archive are the working tree when it was made)."
    );
    let _ = writeln!(
        text,
        "- **Environment:** {}; GPUs the runs recorded: {}.",
        if locked {
            "`uv.lock` pins every Python package"
        } else {
            "no `uv.lock`: package versions are not pinned"
        },
        if gpus.is_empty() {
            "none recorded".to_string()
        } else {
            gpus.join("; ")
        }
    );
    let holding = claims.iter().filter(|claim| claim.holds).count();
    let intact = runs
        .iter()
        .filter(|run| run.fingerprint == "intact")
        .count();
    let _ = writeln!(
        text,
        "- **Results:** {holding} of {} claims hold; {intact} of {} runs have intact fingerprints.\n",
        claims.len(),
        runs.len()
    );

    text.push_str("## Checklist\n\n");
    let checks = [
        ("Code and configuration are included", true),
        ("Dependencies are pinned (uv.lock)", locked),
        (
            "Every run that was started is listed, failed ones included",
            true,
        ),
        (
            "Every claim is recomputed from a run's own outputs",
            claims.iter().all(|claim| claim.holds),
        ),
        (
            "No run's outputs changed after it ended",
            runs.iter()
                .all(|run| !run.fingerprint.starts_with("CHANGED")),
        ),
        ("Hardware is recorded for the runs", !gpus.is_empty()),
        (
            "Every claim was signed off by the researcher",
            claims.iter().all(|claim| claim.signed),
        ),
    ];
    for (check, ok) in checks {
        let _ = writeln!(text, "- [{}] {check}", if ok { "x" } else { " " });
    }

    text.push_str("\n## Claims\n\n| Card | Claim | Metric | Value | Run | Tried | State |\n|---|---|---|---|---|---|---|\n");
    for claim in claims {
        let state = if claim.holds && claim.signed {
            "holds, signed off".to_string()
        } else if claim.holds {
            "holds, not signed off".to_string()
        } else {
            format!(
                "does not hold: {}",
                claim.problem.as_deref().unwrap_or_default()
            )
        };
        let _ = writeln!(
            text,
            "| {} | {} | {} ({}) | {} | {} | {} | {state} |",
            claim.card,
            claim.claim,
            claim.metric,
            claim.agg,
            claims_export::formatted(claim.value, claim.tol),
            claim.run.as_deref().unwrap_or("latest"),
            claim.tried.describe()
        );
    }
    text.push_str("\n## Runs\n\n| Card | Run | Ran on | Ended | Code | Fingerprint |\n|---|---|---|---|---|---|\n");
    for run in runs {
        let _ = writeln!(
            text,
            "| {} | {} | {} | {} | {} | {} |",
            run.card, run.run, run.target, run.state, run.code, run.fingerprint
        );
    }
    text
}

/// Build the package at `out` (a `.tar.gz`); returns a one-line summary.
pub fn build(root: &Path, out: &Path) -> Result<String> {
    let project = Project::load(root)?;
    let tracked = git(root, &["ls-files", "-z"])
        .ok_or_else(|| Error::Config("the project is not a git repository".to_string()))?;
    let mut files: Vec<PathBuf> = tracked
        .split('\0')
        .filter(|name| !name.is_empty())
        .map(PathBuf::from)
        .collect();
    let mut runs = Vec::new();
    let mut gpus = Vec::new();
    for card in &project.cards {
        for run in record::list(root, &card.meta.id)? {
            let dir = run.dir(root);
            for entry in walk(&dir) {
                if let Ok(relative) = entry.strip_prefix(root) {
                    files.push(relative.to_path_buf());
                }
            }
            if let Some(gpu) = run.environment["gpu"]
                .as_str()
                .filter(|gpu| !gpu.is_empty())
                && !gpus.contains(&gpu.to_string())
            {
                gpus.push(gpu.to_string());
            }
            runs.push(run_line(root, &run)?);
        }
    }
    files.retain(|file| root.join(file).is_file() && kept(&root.join(file)));
    files.sort();
    files.dedup();

    let claims = claims_export::collect(root, &project)?;
    let staging = tempfile::tempdir().map_err(Error::io("a temporary folder"))?;
    let commit = git(root, &["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "none".to_string());
    let name = crate::project::scaffold::package_name(root);
    let generated = staging.path().join("hlab");
    std::fs::create_dir_all(&generated).map_err(Error::io(&generated))?;
    crate::util::fs::write_atomic(
        &generated.join("REPRODUCIBILITY.md"),
        report(
            &name,
            &commit,
            &runs,
            &claims,
            &gpus,
            root.join("uv.lock").is_file(),
        ),
    )?;
    crate::util::fs::write_atomic(&generated.join("claims.tex"), claims_export::tex(&claims))?;
    crate::util::fs::write_atomic(&generated.join("claims.json"), claims_export::json(&claims))?;

    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(Error::io(parent))?;
    }
    let archive = std::fs::File::create(out).map_err(Error::io(out))?;
    let encoder = flate2::write::GzEncoder::new(archive, flate2::Compression::default());
    let mut builder = tar::Builder::new(encoder);
    for file in &files {
        let source = root.join(file);
        builder
            .append_path_with_name(&source, file)
            .map_err(Error::io(&source))?;
    }
    builder
        .append_dir_all("hlab", &generated)
        .map_err(Error::io(&generated))?;
    let encoder = builder.into_inner().map_err(Error::io(out))?;
    encoder.finish().map_err(Error::io(out))?;
    let holding = claims.iter().filter(|claim| claim.holds).count();
    Ok(format!(
        "Wrote {} with {} files, {} runs and {holding} of {} claims holding; see hlab/REPRODUCIBILITY.md inside.",
        out.display(),
        files.len(),
        runs.len(),
        claims.len()
    ))
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else {
            found.push(path);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(holds: bool) -> ExportedClaim {
        ExportedClaim {
            card: "e0001".to_string(),
            card_title: "LR".to_string(),
            claim: "best".to_string(),
            metric: "acc".to_string(),
            agg: "max".to_string(),
            value: 0.83,
            tol: 0.01,
            run: Some("r1".to_string()),
            tests: None,
            holds,
            problem: (!holds).then(|| "changed".to_string()),
            tried: Default::default(),
            signed: holds,
        }
    }

    fn run(fingerprint: &str) -> RunLine {
        RunLine {
            card: "e0001".to_string(),
            run: "r1".to_string(),
            target: "local".to_string(),
            state: "exit 0".to_string(),
            code: "5a56541".to_string(),
            fingerprint: fingerprint.to_string(),
        }
    }

    #[test]
    fn the_report_ticks_only_what_the_records_show() {
        let good = report(
            "lpl",
            "abc1234",
            &[run("intact")],
            &[claim(true)],
            &["RTX 4060".to_string()],
            true,
        );
        assert!(
            good.contains("- [x] Every claim is recomputed from a run's own outputs"),
            "{good}"
        );
        assert!(
            good.contains("| e0001 | best | acc (max) | 0.83 | r1 | 0 configurations, 0 runs | holds, signed off |"),
            "{good}"
        );
        let bad = report(
            "lpl",
            "abc1234",
            &[run("CHANGED: metrics.jsonl")],
            &[claim(false)],
            &[],
            false,
        );
        assert!(
            bad.contains("- [ ] Every claim was signed off by the researcher"),
            "{bad}"
        );
        assert!(
            bad.contains("- [ ] No run's outputs changed after it ended"),
            "{bad}"
        );
        assert!(
            bad.contains("- [ ] Hardware is recorded for the runs"),
            "{bad}"
        );
        assert!(bad.contains("does not hold: changed"), "{bad}");
    }

    #[test]
    fn model_weights_stay_out_of_the_package() {
        let dir = tempfile::tempdir().unwrap();
        let weights = dir.path().join("model.pt");
        std::fs::write(&weights, "w").unwrap();
        let notes = dir.path().join("notes.md");
        std::fs::write(&notes, "n").unwrap();
        assert!(!kept(&weights));
        assert!(kept(&notes));
    }
}
