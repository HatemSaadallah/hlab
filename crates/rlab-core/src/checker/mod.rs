//! The independent checker: the only way a card reaches `done`.
//!
//! `run_check` builds a read-only review prompt for the card, runs every configured
//! checker, applies the project's pass policy, writes the verdict to
//! `research/checks/<card>/NNN.{json,md}`, and moves the card to done (pass) or back to
//! its lint step (fail). A checker that cannot run is an error, never a failed verdict.

pub mod backends;
pub mod config;
pub mod verdict;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::{Card, GateState, Status};
use crate::project::playbook::Playbook;
use crate::project::trace::{self, TraceEvent, TraceKind};
use crate::workflow::hash_file;

use config::ProjectChecks;
use verdict::{CheckRecord, CheckerResult};

const REVIEW_GATE: &str = "G4";

pub fn run_check(root: &Path, card_id: &str) -> Result<CheckRecord> {
    let project = Project::load(root)?;
    let card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?
        .clone();
    if card.meta.status != Status::Check {
        return Err(Error::Config(format!(
            "{card_id} is `{}`, not waiting for the checker",
            card.meta.status.name()
        )));
    }
    let playbook = project.playbook(&card)?;
    let checks = ProjectChecks::load(root)?;
    let reviewed = reviewed_files(root, &card, &playbook)?;
    let number = next_number(&checks_dir(root, card_id))?;
    let prompt = review_prompt(root, &card, &playbook, &reviewed, &checks);
    let work_dir = root
        .join("research/.rlab/check")
        .join(card_id)
        .join(format!("{number:03}"));
    let files = backends::CheckFiles::write(&work_dir, &prompt)?;
    let mut results = Vec::new();
    for (name, config) in checks.selected()? {
        let verdict = backends::run(&name, &config, root, card_id, &files)?;
        results.push(CheckerResult {
            checker: name,
            passed: verdict.passed(),
            verdict,
        });
    }
    let passed_count = results.iter().filter(|result| result.passed).count();
    let record = CheckRecord {
        number,
        card: card_id.to_string(),
        passed: checks.check.policy.passes(passed_count, results.len()),
        results,
        reviewed,
    };
    save_record(root, &record)?;
    apply_to_card(&project, card, &playbook, &record)?;
    Ok(record)
}

/// The most recent check of a card, if it has been checked.
pub fn latest_record(root: &Path, card_id: &str) -> Result<Option<CheckRecord>> {
    let number = next_number(&checks_dir(root, card_id))? - 1;
    if number == 0 {
        return Ok(None);
    }
    let path = checks_dir(root, card_id).join(format!("{number:03}.json"));
    let text = std::fs::read_to_string(&path).map_err(|source| Error::Io { path, source })?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|source| Error::Trace { line: 0, source })
}

pub fn checks_dir(root: &Path, card_id: &str) -> PathBuf {
    root.join("research/checks").join(card_id)
}

/// Every file the playbook's steps produced, with its hash.
fn reviewed_files(
    root: &Path,
    card: &Card,
    playbook: &Playbook,
) -> Result<BTreeMap<String, String>> {
    let mut reviewed = BTreeMap::new();
    for step in &playbook.steps {
        for template in &step.produces {
            let relative = template.replace("{id}", &card.meta.id);
            let path = root.join(&relative);
            if path.exists() {
                reviewed.insert(relative, hash_file(&path)?);
            }
        }
    }
    Ok(reviewed)
}

fn next_number(dir: &Path) -> Result<u32> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(1),
        Err(source) => {
            return Err(Error::Io {
                path: dir.to_path_buf(),
                source,
            });
        }
    };
    let count = entries
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .count();
    Ok(count as u32 + 1)
}

fn review_prompt(
    root: &Path,
    card: &Card,
    playbook: &Playbook,
    reviewed: &BTreeMap<String, String>,
    checks: &ProjectChecks,
) -> String {
    let id = &card.meta.id;
    let check_step = playbook
        .steps
        .last()
        .map(|step| step.summary.as_str())
        .unwrap_or_default();
    let files: Vec<String> = reviewed.keys().map(|path| format!("- {path}")).collect();
    let rubrics = rubric_text(root, checks);
    let runs = runs_listing(root, id);
    format!(
        "You are the independent checker for card `{id}` (\"{title}\") in an rlab research \
project. You did not do this work. Review it read-only and be strict: the card only counts as \
done if you pass it.\n\n\
Read: research/cards/{id}.md (the card), research/traces/{id}.jsonl (every step, tool call, \
file and answer), research/experiments/{id}/run.lock if present (the frozen plan), every file \
below, and the code they refer to. Follow AGENTS.md or .claude/skills/project-rules if present.\n\n\
Files produced:\n{files}\n\n\
Playbook: {playbook} ({summary}). What this check is for: {check_step}\n\n\
Check at least:\n\
- Each required file has real content, not a placeholder.\n\
- Decisions marked as the researcher's (in the trace as questions) were asked, not assumed.\n\
- The conclusion follows from the recorded numbers, including results against the hypothesis.\n\
- The baseline comparison is fair (same data, budget and seeds).\n\
- No train/test leakage, no selection on test data, seeds recorded.\n\
- Frozen files were not changed after pre-registration.\n\
- Code follows the project rules and is tested.\n\
- The code that ran implements the frozen plan (hypothesis.md, config.yaml, run.sh in run.lock), \
not a quietly different method.\n\
- Known research-agent pitfalls: benchmarks chosen because they flatter the result; test data \
used for training, tuning or selection; metrics misused or swapped; only favourable runs reported \
(compare the runs list below against the claims); numbers taken from the wrong run, metric or split; \
synthetic or substitute data used without the researcher agreeing.\n\
{runs}\n\
{rubrics}\n\
Answer with the verdict JSON. Use blocker or major for anything that makes the result wrong \
or unsupported, minor for polish. Say pass only if there are no blocker or major findings.",
        title = card.meta.title,
        files = if files.is_empty() {
            "- (none)".to_string()
        } else {
            files.join("\n")
        },
        playbook = playbook.title,
        summary = playbook.summary,
    )
}

/// Every run the card launched, including failed and abandoned ones, so the checker can
/// see whether the claims report all of them.
fn runs_listing(root: &Path, card_id: &str) -> String {
    let Ok(runs) = crate::runs::record::list(root, card_id) else {
        return String::new();
    };
    if runs.is_empty() {
        return "Runs launched: none.".to_string();
    }
    let lines: Vec<String> = runs
        .iter()
        .map(|run| {
            let state = match run.local_state(root) {
                crate::runs::RunState::Running => "running or lost".to_string(),
                crate::runs::RunState::Finished(code) => format!("exit {code}"),
            };
            let config = run
                .config_hash
                .as_deref()
                .map_or("?", |hash| &hash[..12.min(hash.len())]);
            format!(
                "- {} {:?} on {}: {state}, config {config}",
                run.run, run.kind, run.target
            )
        })
        .collect();
    format!("Runs launched (all of them):\n{}", lines.join("\n"))
}

fn rubric_text(root: &Path, checks: &ProjectChecks) -> String {
    checks
        .checkers
        .values()
        .filter_map(|config| config.rubric.as_ref())
        .filter_map(|path| std::fs::read_to_string(root.join(path)).ok())
        .map(|text| format!("\nProject rubric:\n{text}\n"))
        .collect()
}

fn save_record(root: &Path, record: &CheckRecord) -> Result<()> {
    let dir = checks_dir(root, &record.card);
    let io_error = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::Io { path, source }
    };
    std::fs::create_dir_all(&dir).map_err(io_error(&dir))?;
    let json_path = dir.join(format!("{:03}.json", record.number));
    let text =
        serde_json::to_string_pretty(record).map_err(|source| Error::Trace { line: 0, source })?;
    std::fs::write(&json_path, text).map_err(io_error(&json_path))?;
    let md_path = dir.join(format!("{:03}.md", record.number));
    std::fs::write(&md_path, record.markdown()).map_err(io_error(&md_path))
}

/// Pass: the card is done and bound to the files reviewed. Fail: it goes back to the
/// step before the checker, so the agent fixes the findings and resubmits.
fn apply_to_card(
    project: &Project,
    mut card: Card,
    playbook: &Playbook,
    record: &CheckRecord,
) -> Result<()> {
    let check_index = playbook.steps.len() - 1;
    let check_step = playbook.steps[check_index].id.clone();
    if record.passed {
        card.meta.status = Status::Done;
        card.meta
            .gates
            .insert(REVIEW_GATE.to_string(), GateState::Pass);
        card.meta.bound_hash = Some(bound_hash(&record.reviewed));
    } else {
        card.meta.status = Status::Implement;
        card.meta.step = playbook.steps[check_index.saturating_sub(1)].id.clone();
        card.meta
            .gates
            .insert(REVIEW_GATE.to_string(), GateState::Fail(record.number));
    }
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{}.md", card.meta.id));
    std::fs::write(&path, card.render()?).map_err(|source| Error::Io { path, source })?;
    let event = TraceKind::Verdict {
        number: record.number,
        passed: record.passed,
        summary: record.summary(),
    };
    trace::append(
        &project.trace_path(&card.meta.id),
        &TraceEvent::now(&card.meta.id, &check_step, event),
    )
}

/// One hash over every reviewed file's hash, stored on a passed card.
pub fn bound_hash(reviewed: &BTreeMap<String, String>) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for (path, hash) in reviewed {
        hasher.update(path.as_bytes());
        hasher.update(hash.as_bytes());
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
