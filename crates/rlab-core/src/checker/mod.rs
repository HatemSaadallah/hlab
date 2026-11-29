//! The independent checker: the only way a card reaches `done`.
//!
//! `run_check` builds a read-only review prompt for the card, runs every configured
//! checker, applies the project's pass policy, writes the verdict to
//! `research/checks/<card>/NNN.{json,md}`, and moves the card to done (pass) or back to
//! its lint step (fail). A checker that cannot run is an error, never a failed verdict.

pub mod backends;
pub mod config;
pub mod plan_review;
pub mod second_analyst;
pub mod skill_flags;
pub mod verdict;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::Card;
use crate::project::playbook::Playbook;
use crate::project::trace::{self, TraceEvent, TraceKind};
use crate::util::hash::output_hashes;

use crate::types::{Gate, GateState, Status};
use config::ProjectChecks;
use verdict::{CheckRecord, CheckerResult};

const REVIEW_GATE: Gate = Gate::G4;

pub fn run_check(root: &Path, card_id: &str) -> Result<CheckRecord> {
    run_check_with(root, card_id, &crate::skills::SkillHomes::from_env())
}

/// [`run_check`], finding the Checker role's skills under `homes`.
pub fn run_check_with(
    root: &Path,
    card_id: &str,
    homes: &crate::skills::SkillHomes,
) -> Result<CheckRecord> {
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
    let work_dir = crate::project::layout::check_work_dir(root)
        .join(card_id)
        .join(format!("{number:03}"));
    let files = backends::CheckFiles::write(&work_dir, &prompt)?;
    let skills = skill_flags::checker_skills(root, &checks, homes)?;
    let mut results = Vec::new();
    for (name, config) in checks.selected()? {
        let verdict = backends::run(&name, &config, root, card_id, &files, &skills)?;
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
    // A check takes minutes. If the card changed meanwhile (a workflow revision redid,
    // retired or outdated it, or the check was skipped), the verdict is about work that
    // no longer stands: it is kept with the checks but never written back.
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let current = Project::load(root)?;
    if current.card(card_id) != Some(&card) {
        let what = format!(
            "The checker's verdict {:03} came after the substep changed, so it was kept but not applied",
            record.number
        );
        crate::project::decisions::event(root, Some(card_id), &what)?;
        return Err(Error::Config(format!(
            "{card_id} changed while it was being checked (a workflow revision or a skipped check); verdict {:03} is kept in its checks but does not count",
            record.number
        )));
    }
    apply_to_card(&current, card, &playbook, &record)?;
    Ok(record)
}

/// The most recent check of a card, if it has been checked.
pub fn latest_record(root: &Path, card_id: &str) -> Result<Option<CheckRecord>> {
    let number = next_number(&checks_dir(root, card_id))? - 1;
    if number == 0 {
        return Ok(None);
    }
    let path = checks_dir(root, card_id).join(format!("{number:03}.json"));
    let text = std::fs::read_to_string(&path).map_err(Error::io(&path))?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|source| Error::Trace { line: 0, source })
}

pub fn checks_dir(root: &Path, card_id: &str) -> PathBuf {
    crate::project::layout::checks_dir(root).join(card_id)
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
                reviewed.extend(output_hashes(root, &relative)?);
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
        "You are the independent checker for card `{id}` (\"{title}\") in an Assay research \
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
                crate::types::RunState::Running => "running or lost".to_string(),
                crate::types::RunState::Finished(code) => format!("exit {code}"),
            };
            let config = run
                .config_hash
                .as_deref()
                .map_or("?", |hash| &hash[..12.min(hash.len())]);
            let took = took_minutes(root, run)
                .map(|minutes| format!(", took {minutes} min"))
                .unwrap_or_default();
            format!(
                "- {} {:?} on {}: {state}{took}, config {config}",
                run.run, run.kind, run.target
            )
        })
        .collect();
    format!("Runs launched (all of them):\n{}", lines.join("\n"))
}

/// How long a finished run took, from its start to its exit code being written.
fn took_minutes(root: &Path, run: &crate::runs::record::RunRecord) -> Option<u64> {
    let ended = std::fs::metadata(run.dir(root).join("exit_code"))
        .and_then(|meta| meta.modified())
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    Some(ended.saturating_sub(run.started_ms) / 60_000)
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
    let json_path = dir.join(format!("{:03}.json", record.number));
    let text =
        serde_json::to_string_pretty(record).map_err(|source| Error::Trace { line: 0, source })?;
    crate::util::fs::write_atomic(&json_path, text)?;
    let md_path = dir.join(format!("{:03}.md", record.number));
    crate::util::fs::write_atomic(&md_path, record.markdown())
}

/// Skip the independent check of a card waiting for it: the card is done, its review
/// gate is recorded as skipped (never as passed), and the decision log says why.
pub fn skip_check(root: &Path, card_id: &str, reason: &str) -> Result<()> {
    let project = Project::load(root)?;
    let mut card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?
        .clone();
    if card.meta.status != Status::Check {
        return Err(Error::Config(format!(
            "`{card_id}` is not waiting for its check"
        )));
    }
    let playbook = project.playbook(&card)?;
    let check_step = playbook
        .steps
        .last()
        .map_or_else(|| card.meta.step.clone(), |step| step.id.clone());
    card.meta.status = Status::Done;
    card.meta.gates.insert(REVIEW_GATE, GateState::Skipped);
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{}.md", card.meta.id));
    crate::util::fs::write_atomic(&path, card.render()?)?;
    let event = TraceKind::Message {
        session: String::new(),
        uuid: String::new(),
        role: crate::project::trace::Role::Checker,
        summary: format!("Check skipped: {reason}"),
        text: None,
    };
    trace::append(
        &project.trace_path(card_id),
        &TraceEvent::now(card_id, &check_step, event),
    )?;
    crate::project::decisions::record(
        root,
        &crate::project::decisions::Entry {
            author: crate::project::decisions::Author::Researcher,
            task: Some(card_id),
            what: "Skipped the independent check; the substep counts as done, unchecked",
            why: Some(reason),
        },
    )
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
        card.meta.gates.insert(REVIEW_GATE, GateState::Pass);
        card.meta.bound_hash = Some(bound_hash(&record.reviewed));
    } else {
        card.meta.status = Status::Implement;
        card.meta.step = playbook.steps[check_index.saturating_sub(1)].id.clone();
        card.meta
            .gates
            .insert(REVIEW_GATE, GateState::Fail(record.number));
    }
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{}.md", card.meta.id));
    crate::util::fs::write_atomic(&path, card.render()?)?;
    let event = TraceKind::Verdict {
        number: record.number,
        passed: record.passed,
        summary: record.summary(),
    };
    trace::append(
        &project.trace_path(&card.meta.id),
        &TraceEvent::now(&card.meta.id, &check_step, event),
    )?;
    let verdict = if record.passed { "passed" } else { "failed" };
    crate::project::decisions::event(
        &project.root,
        Some(&card.meta.id),
        &format!(
            "The checker {verdict} it (verdict {:03}): {}",
            record.number,
            record.summary()
        ),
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
    crate::util::hash::hex(&hasher.finalize())
}
