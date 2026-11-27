//! Offline harness optimization CLI helpers: `rlab harness mine` (weakness mining from
//! project traces & verdicts) and `rlab harness check-diff` (admission guardrail verifying
//! mutable allowlist + RRSI prompt parsimony).

use std::path::Path;
use std::process::Command;

use rlab_core::agent::harness_guard::{
    check_diff_allowlist, check_prompt_parsimony, mine_trace_weaknesses,
};
use rlab_core::error::{Error, Result};

pub fn mine(project: &Path, json: bool) -> Result<String> {
    let report = mine_trace_weaknesses(project)?;
    if json {
        serde_json::to_string_pretty(&report).map_err(|err| Error::Config(err.to_string()))
    } else {
        Ok(report.markdown())
    }
}

pub fn check_diff(repo: &Path, base: &str, max_growth_ratio: f64) -> Result<String> {
    let output = Command::new("git")
        .args(["diff", "--name-only", base])
        .current_dir(repo)
        .output()
        .map_err(Error::io("git"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Config(format!("git diff failed: {}", stderr.trim())));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let paths: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if let Err(rejected) = check_diff_allowlist(&paths) {
        return Err(Error::Config(format!(
            "candidate harness diff modifies protected files: {}",
            rejected.join(", ")
        )));
    }
    let baseline_bytes = git_prompt_bytes(repo, base)?;
    let candidate_bytes = working_prompt_bytes(repo)?;
    check_prompt_parsimony(baseline_bytes, candidate_bytes, max_growth_ratio)
        .map_err(Error::Config)?;
    Ok(format!(
        "OK: {} changed file(s) inside mutable allowlist; prompts {} -> {} bytes.",
        paths.len(),
        baseline_bytes,
        candidate_bytes
    ))
}

fn git_prompt_bytes(repo: &Path, base: &str) -> Result<usize> {
    let list = Command::new("git")
        .args(["ls-tree", "-r", "--name-only", base, "--", "assets/prompts"])
        .current_dir(repo)
        .output()
        .map_err(Error::io("git"))?;
    if !list.status.success() {
        return Ok(0);
    }
    let mut total = 0usize;
    for file in String::from_utf8_lossy(&list.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let show = Command::new("git")
            .args(["show", &format!("{base}:{file}")])
            .current_dir(repo)
            .output()
            .map_err(Error::io("git"))?;
        if show.status.success() {
            total += show.stdout.len();
        }
    }
    Ok(total)
}

fn working_prompt_bytes(repo: &Path) -> Result<usize> {
    let dir = repo.join("assets/prompts");
    if !dir.is_dir() {
        return Ok(0);
    }
    let mut total = 0usize;
    for entry in std::fs::read_dir(&dir)
        .map_err(Error::io(&dir))?
        .filter_map(std::result::Result::ok)
    {
        if entry.path().is_file() {
            total += std::fs::metadata(entry.path())
                .map_err(Error::io(entry.path()))?
                .len() as usize;
        }
    }
    Ok(total)
}
