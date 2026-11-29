//! The planner: a temporary task whose agent may only read and propose a workflow.

use std::path::Path;

use super::proposal::Proposal;
use super::store;
use crate::error::{Error, Result};
use crate::project::card::{Card, CardMeta};
use crate::project::playbook::{Playbook, Step};
use crate::project::scaffold::next_card_number;
use crate::project::trace::{self, TraceEvent, TraceKind};
use crate::project::{Project, decisions};
use crate::types::{Kind, Status, StepKind};
use crate::util::fs;
use crate::util::text::{first_line_title, slug};

const PLANNER_PREFIX: &str = "draft-";
pub const PLANNING_STEP: &str = "planning";

pub fn planner_playbook_id(planner_id: &str) -> String {
    format!("{PLANNER_PREFIX}{planner_id}")
}

/// Whether a card is a planner rather than a task that does work.
pub fn is_planner(card: &Card) -> bool {
    card.meta.playbook == planner_playbook_id(&card.meta.id)
}

/// The planner currently drafting a workflow, if any.
pub fn active_planner(project: &Project) -> Option<&Card> {
    project
        .cards
        .iter()
        .find(|card| is_planner(card) && card.meta.status != Status::Abandoned)
}

/// Start planning a new workflow from the researcher's prompt.
pub fn start_planning(root: &Path, prompt: &str) -> Result<Card> {
    if prompt.trim().is_empty() {
        return Err(Error::Config(
            "write what you want to research before planning".to_string(),
        ));
    }
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let project = Project::load(root)?;
    ensure_no_active_workflow(root, &project)?;
    if let Some(planner) = active_planner(&project) {
        return Err(Error::Config(format!(
            "a plan is already being drafted (`{}`); approve or discard it first",
            planner.meta.title
        )));
    }
    let title = first_line_title(prompt, 80, "New research plan");
    let card = create_planner(&project, &title, prompt, None)?;
    decisions::by_researcher(
        root,
        Some(&card.meta.id),
        &format!("Asked for a plan: {}", card.meta.title),
    )?;
    Ok(card)
}

/// Write a new planner card, its playbook and its trace. A planner that revises the
/// approved workflow names that workflow as its `parent`.
pub(super) fn create_planner(
    project: &Project,
    title: &str,
    request: &str,
    parent: Option<&str>,
) -> Result<Card> {
    let kind = Kind::Feature;
    let id = format!(
        "{}{:04}-{}",
        kind.id_prefix(),
        next_card_number(project),
        slug(title)
    );
    let playbook = planner_playbook(&id);
    playbook.save_generated(&project.research_dir())?;
    let mut card = planner_card(&id, kind, title.to_string(), request, &playbook);
    card.meta.parent = parent.map(str::to_string);
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{id}.md"));
    if !fs::create_new(&path, &card.render()?)? {
        Playbook::remove_generated(&project.research_dir(), &playbook.id)?;
        return Err(Error::Config(format!("a card named `{id}` already exists")));
    }
    trace::append(
        &project.trace_path(&id),
        &TraceEvent::now(&id, PLANNING_STEP, TraceKind::StepEntered),
    )?;
    Ok(card)
}

/// Save the planner's proposal as its draft. Returns the draft's revision.
pub fn propose(root: &Path, planner_id: &str, proposal: &Proposal) -> Result<String> {
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let project = Project::load(root)?;
    let card = project
        .card(planner_id)
        .ok_or_else(|| Error::UnknownCard(planner_id.to_string()))?;
    if !is_planner(card) || card.meta.status == Status::Abandoned {
        return Err(Error::Config(
            "only an active planner can propose a workflow".to_string(),
        ));
    }
    if super::revision::is_revision_planner(card) {
        return Err(Error::Config(
            "this planner changes the approved workflow; submit the change with submit_revision"
                .to_string(),
        ));
    }
    let revision = store::save_draft(root, planner_id, proposal)?;
    let what = format!(
        "The planner proposed “{}” ({} major steps, {} substeps; revision {revision})",
        proposal.title,
        proposal.major_steps.len(),
        proposal.substeps().count()
    );
    decisions::event(root, Some(planner_id), &what)?;
    Ok(revision)
}

/// Refuse to plan while an approved workflow still has unsettled substeps.
pub fn ensure_no_active_workflow(root: &Path, project: &Project) -> Result<()> {
    match store::load_manifest(root)? {
        Some(manifest) if !manifest.is_finished(project) => Err(Error::Config(
            "the current workflow is still running; change it with a revision, or finish or abandon it before planning another"
                .to_string(),
        )),
        _ => Ok(()),
    }
}

/// Stop the current workflow: every substep that has not passed is marked abandoned,
/// so a new workflow can be planned. Nothing is deleted.
pub fn abandon_workflow(root: &Path) -> Result<usize> {
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let project = Project::load(root)?;
    let Some(manifest) = store::load_manifest(root)? else {
        return Ok(0);
    };
    let mut abandoned = 0;
    for task_id in manifest.tasks.values() {
        let Some(card) = project.card(task_id) else {
            continue;
        };
        if matches!(card.meta.status, Status::Done | Status::Abandoned) {
            continue;
        }
        let mut card = card.clone();
        card.meta.status = Status::Abandoned;
        let path = project
            .research_dir()
            .join("cards")
            .join(format!("{task_id}.md"));
        fs::write_atomic(&path, card.render()?.as_bytes())?;
        abandoned += 1;
    }
    let what = format!(
        "Abandoned the workflow “{}”; {abandoned} unfinished substeps stopped",
        manifest.proposal.title
    );
    decisions::by_researcher(root, None, &what)?;
    Ok(abandoned)
}

/// Discard a planner and its draft without approving anything. Its trace is kept.
pub fn discard_planner(root: &Path, planner_id: &str) -> Result<()> {
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let project = Project::load(root)?;
    let card = project
        .card(planner_id)
        .ok_or_else(|| Error::UnknownCard(planner_id.to_string()))?;
    if !is_planner(card) {
        return Err(Error::Config(format!("`{planner_id}` is not a planner")));
    }
    let mut card = card.clone();
    card.meta.status = Status::Abandoned;
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{planner_id}.md"));
    fs::write_atomic(&path, card.render()?.as_bytes())?;
    store::remove_draft(root, planner_id)?;
    super::revision::remove_draft(root, planner_id)?;
    decisions::by_researcher(root, Some(planner_id), "Discarded the plan")
}

fn planner_card(id: &str, kind: Kind, title: String, prompt: &str, playbook: &Playbook) -> Card {
    Card {
        meta: CardMeta {
            id: id.to_string(),
            kind,
            title,
            playbook: playbook.id.clone(),
            step: PLANNING_STEP.to_string(),
            status: Status::Plan,
            gates: Default::default(),
            baseline: None,
            parent: None,
            links: Vec::new(),
            bound_hash: None,
            questions: Vec::new(),
            budget_hours: None,
        },
        body: prompt.trim().to_string(),
    }
}

fn step(id: &str, title: &str, kind: StepKind, summary: &str) -> Step {
    Step {
        id: id.to_string(),
        title: title.to_string(),
        kind,
        summary: summary.to_string(),
        produces: Vec::new(),
        tools: Vec::new(),
        ask: Vec::new(),
        gate: None,
        subagent: None,
    }
}

/// A playbook ends with the checker's step; for a planner it is never reached, because
/// approval turns the plan into tasks that are each checked.
fn planner_playbook(planner_id: &str) -> Playbook {
    Playbook {
        id: planner_playbook_id(planner_id),
        title: "Plan the work".to_string(),
        summary: "Propose a grouped workflow for the researcher to review.".to_string(),
        steps: vec![
            step(
                PLANNING_STEP,
                "Draft the workflow",
                StepKind::Work,
                "Read the request and propose a workflow. Do not execute it.",
            ),
            step(
                "check",
                "Independent check",
                StepKind::Check,
                "Each approved substep is checked on its own.",
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_plan_is_drafted_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        start_planning(dir.path(), "Compare two learning rates").unwrap();
        let second = start_planning(dir.path(), "Something else")
            .unwrap_err()
            .to_string();
        assert!(second.contains("already being drafted"), "{second}");
    }

    #[test]
    fn discarding_a_planner_allows_a_new_plan() {
        let dir = tempfile::tempdir().unwrap();
        let planner = start_planning(dir.path(), "First idea").unwrap();
        discard_planner(dir.path(), &planner.meta.id).unwrap();
        assert!(start_planning(dir.path(), "Second idea").is_ok());
    }

    #[test]
    fn empty_prompts_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(start_planning(dir.path(), "   ").is_err());
    }
}
