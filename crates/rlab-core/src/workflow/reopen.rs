//! Reopening a substep that is already done, because the researcher wants something
//! changed. It goes back to the step before the checker, so the change is checked again
//! like any other work: a reopened substep never keeps its old pass.

use std::path::Path;

use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::Card;
use crate::project::decisions;
use crate::project::plan;
use crate::project::trace::{self, Role, TraceEvent, TraceKind};
use crate::types::{Gate, GateState, Status};

/// The gate the independent checker owns.
const REVIEW_GATE: Gate = Gate::G4;

/// Where a reopened substep stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reopened {
    /// The step it went back to.
    pub step: String,
    /// Titles of substeps that build on it and are already being checked or done: they
    /// used the old result and are not redone on their own.
    pub built_on: Vec<String>,
}

/// Move a done card back to its last working step, with `notes` saying what to change.
pub fn reopen(root: &Path, card_id: &str, notes: &str) -> Result<Reopened> {
    let notes = notes.trim();
    if notes.is_empty() {
        return Err(Error::Config(
            "say what should change before reopening".to_string(),
        ));
    }
    let project = Project::load(root)?;
    let card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?
        .clone();
    if card.meta.status != Status::Done {
        return Err(Error::Config(format!(
            "`{card_id}` is not done, so there is nothing to reopen"
        )));
    }
    let step = send_back(&project, card)?;
    record(&project, card_id, &step, &format!("Reopened: {notes}"))?;
    decisions::by_researcher(
        root,
        Some(card_id),
        &format!("Reopened it after it was done, to change: {notes}"),
    )?;
    Ok(Reopened {
        built_on: built_on(root, &project, card_id)?,
        step,
    })
}

/// Send an out-of-date substep back to work: a workflow revision changed a substep it
/// builds on, and that one has now passed its check again. Returns the step it is on.
pub fn rerun_out_of_date(root: &Path, card_id: &str, why: &str) -> Result<String> {
    let project = Project::load(root)?;
    let card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?
        .clone();
    if card.meta.status != Status::Stale {
        return Err(Error::Config(format!(
            "`{card_id}` is not out of date, so there is nothing to rerun"
        )));
    }
    let step = send_back(&project, card)?;
    let summary = format!("Rerun after a workflow revision: {why}");
    record(&project, card_id, &step, &summary)?;
    decisions::event(
        root,
        Some(card_id),
        &format!("Sent back to work after a workflow revision: {why}"),
    )?;
    Ok(step)
}

/// Move `card` to its last working step with its old pass cleared. Returns the step.
fn send_back(project: &Project, mut card: Card) -> Result<String> {
    let card_id = card.meta.id.clone();
    let playbook = project.playbook(&card)?;
    // The last step is the independent checker's; work resumes on the one before it.
    let step = playbook
        .steps
        .iter()
        .rev()
        .nth(1)
        .ok_or_else(|| Error::Config(format!("`{card_id}` has no step to work on")))?
        .id
        .clone();
    card.meta.status = Status::Implement;
    card.meta.step = step.clone();
    card.meta.gates.insert(REVIEW_GATE, GateState::Pending);
    card.meta.bound_hash = None;
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{card_id}.md"));
    crate::util::fs::write_atomic(&path, card.render()?)?;
    Ok(step)
}

/// The trace note and step change.
fn record(project: &Project, card_id: &str, step: &str, summary: &str) -> Result<()> {
    let trace_path = project.trace_path(card_id);
    let note = TraceKind::Message {
        session: String::new(),
        uuid: String::new(),
        role: Role::User,
        summary: summary.to_string(),
        text: None,
    };
    trace::append(&trace_path, &TraceEvent::now(card_id, step, note))?;
    trace::append(
        &trace_path,
        &TraceEvent::now(card_id, step, TraceKind::StepEntered),
    )
}

/// Substeps that depend on this one and have already been through their own work.
fn built_on(root: &Path, project: &Project, card_id: &str) -> Result<Vec<String>> {
    let Some(manifest) = plan::load_manifest(root)? else {
        return Ok(Vec::new());
    };
    let Some(substep) = manifest.substep_of_task(card_id) else {
        return Ok(Vec::new());
    };
    let dependents = manifest
        .proposal
        .major_steps
        .iter()
        .flat_map(|major| &major.substeps)
        .filter(|other| other.depends_on.contains(&substep.id));
    let mut titles = Vec::new();
    for dependent in dependents {
        let card = manifest
            .task_of(&dependent.id)
            .and_then(|task| project.card(task));
        if card.is_some_and(|card| matches!(card.meta.status, Status::Check | Status::Done)) {
            titles.push(dependent.title.clone());
        }
    }
    Ok(titles)
}
