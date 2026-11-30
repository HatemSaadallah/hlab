//! Moving a card through its playbook. The agent finishes a step by calling
//! `complete_step`; Assay checks the step's contract (required files, and the gate if the
//! step is one) before the card moves on, and records everything in the trace.
//! Checker steps can never be completed this way: only the checker passes a card.

mod changed_files;
pub mod claims;
pub mod claims_export;
pub mod code_gate;
pub mod hypotheses;
mod reopen;
pub mod signoff;

pub use changed_files::record_changed_files;
pub use reopen::{Reopened, reopen, rerun_out_of_date};

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::Card;
use crate::project::decisions;
use crate::project::plan;
use crate::project::playbook::{Playbook, Step};
use crate::project::trace::{self, TraceEvent, TraceKind};

/// Why a step could not be completed. Shown to the agent so it can fix the problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    PlanNotApproved,
    /// Substeps of the workflow that must pass their checks first.
    WaitingOn(Vec<String>),
    WrongStep {
        current: String,
    },
    CheckerOnly,
    MissingFiles(Vec<String>),
    /// The step's gate failed, or (without a gate) the run step's own check.
    GateFailed {
        gate: Option<Gate>,
        reasons: Vec<String>,
    },
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::PlanNotApproved => {
                write!(
                    f,
                    "the proposed flow must be approved before work can begin"
                )
            }
            Refusal::WaitingOn(substeps) => write!(
                f,
                "this substep waits on {} to pass their checks first",
                substeps.join(", ")
            ),
            Refusal::WrongStep { current } => write!(f, "the card is on step `{current}`"),
            Refusal::CheckerOnly => write!(f, "only the checker can complete a checker step"),
            Refusal::MissingFiles(files) => {
                write!(f, "missing required files: {}", files.join(", "))
            }
            Refusal::GateFailed {
                gate: Some(gate),
                reasons,
            } => write!(
                f,
                "gate {gate} ({}) failed: {}",
                gate.title(),
                reasons.join("; ")
            ),
            Refusal::GateFailed {
                gate: None,
                reasons,
            } => write!(f, "the run is not done yet: {}", reasons.join("; ")),
        }
    }
}

/// The step the card is on after a successful completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advanced {
    pub next_step: String,
    pub status: Status,
}

pub type Outcome = std::result::Result<Advanced, Refusal>;

pub fn complete_step(root: &Path, card_id: &str, step_id: &str) -> Result<Outcome> {
    let project = Project::load(root)?;
    let card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?
        .clone();
    if plan::is_planner(&card) {
        return Ok(Err(Refusal::PlanNotApproved));
    }
    if let Some(waiting) = unfinished_prerequisites(root, &project, card_id)? {
        return Ok(Err(Refusal::WaitingOn(waiting)));
    }
    let playbook = project.playbook(&card)?;
    let trace_path = project.trace_path(card_id);
    if card.meta.step != step_id {
        return Ok(Err(Refusal::WrongStep {
            current: card.meta.step.clone(),
        }));
    }
    let index = playbook
        .step_index(step_id)
        .ok_or_else(|| Error::UnknownPlaybook(format!("{} step {step_id}", playbook.id)))?;
    let step = &playbook.steps[index];
    if step.kind == StepKind::Check {
        return Ok(Err(Refusal::CheckerOnly));
    }
    // The gate runs first because some gates create their step's files (G1 writes run.lock).
    if let Some(refusal) = run_gate(root, &card, &playbook, index, &trace_path)? {
        record_gate_failure(&project, card, step, &refusal)?;
        decisions::event(
            root,
            Some(card_id),
            &format!("Step `{step_id}` was refused: {refusal}"),
        )?;
        return Ok(Err(refusal));
    }
    let missing = missing_files(root, &card, step)?;
    if !missing.is_empty() {
        return Ok(Err(Refusal::MissingFiles(missing)));
    }
    let advanced = advance(&project, card, &playbook, index)?;
    let what = if advanced.status == Status::Check {
        format!("Finished step `{step_id}`; handed to the independent checker")
    } else {
        format!("Finished step `{step_id}`; now on `{}`", advanced.next_step)
    };
    decisions::event(root, Some(card_id), &what)?;
    Ok(Ok(advanced))
}

/// Outputs that are not there yet. A folder output with no files in it counts as missing:
/// creating the folder is not producing the output.
fn missing_files(root: &Path, card: &Card, step: &Step) -> Result<Vec<String>> {
    let mut missing = Vec::new();
    for relative in step.produces.iter().map(|template| expand(template, card)) {
        let present = root.join(&relative).exists() && !output_hashes(root, &relative)?.is_empty();
        if !present {
            missing.push(relative);
        }
    }
    Ok(missing)
}

fn expand(template: &str, card: &Card) -> String {
    template.replace("{id}", &card.meta.id)
}

/// Run the mechanical gate a step closes, if any. `None` means it passed.
fn run_gate(
    root: &Path,
    card: &Card,
    playbook: &Playbook,
    index: usize,
    trace_path: &Path,
) -> Result<Option<Refusal>> {
    let step = &playbook.steps[index];
    let mut reasons = if step.kind == StepKind::Run {
        run_reasons(root, card, step)?
    } else {
        Vec::new()
    };
    let lock_path = root.join(lock_file(card));
    match step.gate {
        Some(Gate::G1) if reasons.is_empty() => {
            reasons = freeze(root, card, playbook, index, &lock_path)?
        }
        Some(Gate::G3) => {
            reasons.extend(verify_frozen(root, &lock_path)?);
            reasons.extend(crate::workflow::claims::check_card(
                root,
                &card.meta.id,
                card.meta.kind,
            )?);
            reasons.extend(crate::workflow::code_gate::run(root)?);
            if card.meta.kind == crate::types::Kind::Deck {
                reasons.extend(deck_reasons(root, &card.meta.id)?);
            }
        }
        _ => {}
    }
    // Workflow substeps hand their work straight to the checker, usually without a G3
    // step, so the claims they state are recomputed here: none reaches the checker, or
    // the write-up, without holding.
    let hands_to_checker = playbook
        .steps
        .get(index + 1)
        .is_some_and(|next| next.kind == StepKind::Check);
    if hands_to_checker && step.gate != Some(Gate::G3) {
        reasons.extend(crate::workflow::claims::check_stated(root, &card.meta.id)?);
    }
    let gate = step.gate;
    if reasons.is_empty() {
        if let Some(gate) = gate {
            let event = TraceKind::Gate {
                gate: gate.id().to_string(),
                passed: true,
                reasons: Vec::new(),
            };
            trace::append(trace_path, &TraceEvent::now(&card.meta.id, &step.id, event))?;
        }
        return Ok(None);
    }
    Ok(Some(Refusal::GateFailed { gate, reasons }))
}

/// A run step is done when its run succeeded and logged metrics. For a sweep, the
/// runs are its child cards, which must all be done.
fn run_reasons(root: &Path, card: &Card, step: &Step) -> Result<Vec<String>> {
    if card.meta.kind == crate::types::Kind::Sweep {
        return sweep_children_reasons(root, &card.meta.id);
    }
    let kind = if step.id == "smoke" {
        RunKind::Smoke
    } else {
        RunKind::Full
    };
    let flag = if kind == RunKind::Smoke {
        "--smoke "
    } else {
        ""
    };
    let counts_from = crate::project::plan::load_manifest(root)?
        .map_or(1, |manifest| manifest.results_count_from(&card.meta.id));
    let Some(run) = crate::runs::record::latest_success(root, &card.meta.id, kind, counts_from)?
    else {
        return Ok(vec![format!(
            "no successful {kind:?} run yet: start one with `rlab run {} {flag}` and wait for it to finish",
            card.meta.id
        )
        .to_lowercase()]);
    };
    let metrics = run.dir(root).join("metrics.jsonl");
    let has_rows = std::fs::read_to_string(&metrics).is_ok_and(|text| !text.trim().is_empty());
    if !has_rows {
        return Ok(vec![format!(
            "run {} wrote no metrics to $RLAB_METRICS",
            run.run
        )]);
    }
    Ok(Vec::new())
}

fn sweep_children_reasons(root: &Path, sweep_id: &str) -> Result<Vec<String>> {
    let project = Project::load(root)?;
    let children: Vec<&Card> = project
        .cards
        .iter()
        .filter(|card| card.meta.parent.as_deref() == Some(sweep_id))
        .collect();
    if children.is_empty() {
        return Ok(vec!["the sweep has no child cards yet".to_string()]);
    }
    Ok(children
        .iter()
        .filter(|card| card.meta.status != Status::Done)
        .map(|card| {
            format!(
                "child {} is `{}`, not done",
                card.meta.id,
                card.meta.status.name()
            )
        })
        .collect())
}

fn lock_file(card: &Card) -> String {
    format!("research/experiments/{}/run.lock", card.meta.id)
}

/// G1 pre-registration: hash every file the earlier steps produced into `run.lock`.
/// After this the plan is frozen; G3 refuses the card if any of these files change.
fn freeze(
    root: &Path,
    card: &Card,
    playbook: &Playbook,
    index: usize,
    lock_path: &Path,
) -> Result<Vec<String>> {
    let mut hashes = BTreeMap::new();
    let mut missing = Vec::new();
    for step in &playbook.steps[..index] {
        for template in &step.produces {
            let relative = expand(template, card);
            let path = root.join(&relative);
            if path.exists() {
                hashes.extend(output_hashes(root, &relative)?);
            } else {
                missing.push(format!(
                    "{relative} is missing, so the plan cannot be frozen"
                ));
            }
        }
    }
    if !missing.is_empty() {
        return Ok(missing);
    }
    if hashes.is_empty() {
        return Ok(vec![
            "no files to freeze: earlier steps produced nothing".to_string(),
        ]);
    }
    let text =
        serde_json::to_string_pretty(&hashes).map_err(|source| Error::Trace { line: 0, source })?;
    crate::util::fs::write_text(lock_path, &text)?;
    Ok(Vec::new())
}

/// G3: every file frozen at pre-registration must be unchanged.
fn verify_frozen(root: &Path, lock_path: &Path) -> Result<Vec<String>> {
    let Ok(text) = std::fs::read_to_string(lock_path) else {
        return Ok(Vec::new());
    };
    let frozen: BTreeMap<String, String> =
        serde_json::from_str(&text).map_err(|source| Error::Trace { line: 0, source })?;
    let mut reasons = Vec::new();
    for (relative, expected) in frozen {
        let path = root.join(&relative);
        // Hashed the way it was frozen: a symlink by its target's path, not followed.
        let unchanged = |(key, hash): &(String, String)| *key == relative && *hash == expected;
        if std::fs::symlink_metadata(&path).is_err() {
            reasons.push(format!("{relative} was frozen but is now missing"));
        } else if !output_hashes(root, &relative)?.iter().any(unchanged) {
            reasons.push(format!("{relative} changed after pre-registration"));
        }
    }
    Ok(reasons)
}

use crate::types::RunKind;
use crate::types::{Gate, GateState, Status, StepKind};
use crate::util::hash::output_hashes;

fn record_gate_failure(
    project: &Project,
    mut card: Card,
    step: &Step,
    refusal: &Refusal,
) -> Result<()> {
    let Refusal::GateFailed { gate, reasons } = refusal else {
        return Ok(());
    };
    if let Some(gate) = gate {
        let attempt = match card.meta.gates.get(gate) {
            Some(GateState::Fail(n)) => n + 1,
            _ => 1,
        };
        card.meta.gates.insert(*gate, GateState::Fail(attempt));
        save_card(project, &card)?;
    }
    let event = TraceKind::Gate {
        gate: trace_gate_name(*gate),
        passed: false,
        reasons: reasons.clone(),
    };
    trace::append(
        &project.trace_path(&card.meta.id),
        &TraceEvent::now(&card.meta.id, &step.id, event),
    )
}

fn advance(
    project: &Project,
    mut card: Card,
    playbook: &Playbook,
    index: usize,
) -> Result<Advanced> {
    let step = &playbook.steps[index];
    let next = &playbook.steps[(index + 1).min(playbook.steps.len() - 1)];
    if let Some(gate) = step.gate {
        card.meta.gates.insert(gate, GateState::Pass);
    }
    card.meta.step = next.id.clone();
    card.meta.status = match next.kind {
        StepKind::Check => Status::Check,
        _ => Status::Implement,
    };
    if next.kind == StepKind::Check
        && let Some(gate) = next.gate
    {
        card.meta.gates.insert(gate, GateState::Pending);
    }
    save_card(project, &card)?;
    let trace_path = project.trace_path(&card.meta.id);
    trace::append(
        &trace_path,
        &TraceEvent::now(&card.meta.id, &step.id, TraceKind::StepDone),
    )?;
    trace::append(
        &trace_path,
        &TraceEvent::now(&card.meta.id, &next.id, TraceKind::StepEntered),
    )?;
    Ok(Advanced {
        next_step: next.id.clone(),
        status: card.meta.status,
    })
}

fn save_card(project: &Project, card: &Card) -> Result<()> {
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{}.md", card.meta.id));
    crate::util::fs::write_text(&path, &card.render()?)
}

/// The card's runs that have not ended, as far as their local records know.
fn runs_going(root: &Path, card_id: &str) -> Result<Vec<String>> {
    let now = crate::runs::record::now_ms();
    Ok(crate::runs::record::list(root, card_id)?
        .into_iter()
        .filter(|run| run.local_state(root) == crate::types::RunState::Running)
        .filter(|run| !run.never_launched(now))
        .map(|run| run.run)
        .collect())
}

/// The agent reports that the card cannot go on as planned (missing data, impossible
/// budget, broken premise). This is an honest outcome, not a failure: the card waits
/// for the researcher instead of the agent improvising around the problem.
pub fn block(root: &Path, card_id: &str, reason: &str) -> Result<()> {
    let project = Project::load(root)?;
    let mut card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?
        .clone();
    // A planner that cannot plan says so in its proposal or a question; blocking it
    // would leave a planner no one can approve or discard from the studio.
    if plan::is_planner(&card) {
        return Err(Error::Config(
            "a planner cannot be blocked; ask the researcher instead".to_string(),
        ));
    }
    if let Some(waiting) = unfinished_prerequisites(root, &project, card_id)? {
        return Err(Error::Config(format!(
            "this substep waits on {} to pass their checks first. Waiting for a prerequisite \
             is not a block: end your turn, and Assay starts you again when they pass.",
            waiting.join(", ")
        )));
    }
    let going = runs_going(root, card_id)?;
    if !going.is_empty() {
        return Err(Error::Config(format!(
            "runs {} are still going. Waiting for runs or for cluster capacity is not a block: \
             end your turn, and Assay tells you when each run ends so you can carry on. If the \
             work really cannot go on, cancel those runs first, or ask the researcher with `ask_user`.",
            going.join(", ")
        )));
    }
    card.meta.status = Status::Blocked;
    save_card(&project, &card)?;
    decisions::record(
        root,
        &decisions::Entry {
            author: decisions::Author::Agent,
            task: Some(card_id),
            what: "Reported the task blocked",
            why: Some(reason),
        },
    )?;
    let event = TraceKind::Message {
        session: String::new(),
        uuid: String::new(),
        role: crate::project::trace::Role::Agent,
        summary: format!("Blocked: {reason}"),
        text: None,
    };
    trace::append(
        &project.trace_path(card_id),
        &TraceEvent::now(card_id, &card.meta.step, event),
    )
}

/// The researcher or the lead started a blocked card again: it is worked on, no longer
/// blocked. Returns whether the card was blocked.
pub fn unblock(root: &Path, card_id: &str, by: decisions::Author) -> Result<bool> {
    let project = Project::load(root)?;
    let Some(card) = project.card(card_id) else {
        return Ok(false);
    };
    if card.meta.status != Status::Blocked {
        return Ok(false);
    }
    let mut card = card.clone();
    card.meta.status = Status::Implement;
    save_card(&project, &card)?;
    decisions::record(
        root,
        &decisions::Entry {
            author: by,
            task: Some(card_id),
            what: "Started the blocked task again",
            why: None,
        },
    )?;
    Ok(true)
}

/// For a workflow task, the prerequisite substeps that have not passed yet (`None` when
/// the card is not part of the workflow or nothing is outstanding).
fn unfinished_prerequisites(
    root: &Path,
    project: &Project,
    card_id: &str,
) -> Result<Option<Vec<String>>> {
    let Some(manifest) = plan::load_manifest(root)? else {
        return Ok(None);
    };
    let Some(substep) = manifest.substep_of_task(card_id) else {
        return Ok(None);
    };
    let waiting = manifest.waiting_on(project, &substep.id);
    Ok((!waiting.is_empty()).then_some(waiting))
}

/// How a gate result is named in the trace; a run step without a gate is "run".
fn trace_gate_name(gate: Option<Gate>) -> String {
    gate.map_or("run", Gate::id).to_string()
}

/// The deck's render gate: it renders, or every problem with the slides.
fn deck_reasons(root: &Path, card_id: &str) -> Result<Vec<String>> {
    Ok(match crate::deck::render(root, card_id)? {
        Ok(_) => Vec::new(),
        Err(problems) => problems,
    })
}
