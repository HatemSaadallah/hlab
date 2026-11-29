//! Changing the approved workflow (§11): asking for a change, approving it, and
//! cancelling a run the change makes obsolete. Discarding a change is `discard_plan`.
//!
//! The file steps take the project lock (and cancelling a run may go over ssh), so they
//! run off the workspace thread; only the agent and selection updates run there.

use std::path::Path;

use rlab_core::project::decisions::{self, Author};
use rlab_core::project::plan::revision::{self, AppliedRevision};
use rlab_core::runs::{record, runner};
use tauri::State;

use crate::engine::Engine;

/// Ask a planner to draft a change to the approved workflow from `request`.
#[tauri::command]
#[specta::specta]
pub async fn start_revision(engine: State<'_, Engine>, request: String) -> Result<(), String> {
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    let project = root.clone();
    let planner = super::off_engine(move || {
        revision::start_revision(&project, &request, Author::Researcher)
            .map_err(|err| super::sentence(&err))
    })
    .await?;
    engine
        .call(move |workspace| {
            if workspace.root == root {
                workspace.revision_started(&planner.meta.id);
            }
        })
        .await
}

/// Approve the reviewed change: the workflow gets its next revision and agents follow.
#[tauri::command]
#[specta::specta]
pub async fn approve_revision(
    engine: State<'_, Engine>,
    planner_id: String,
    draft: String,
) -> Result<(), String> {
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    let (project, planner) = (root.clone(), planner_id.clone());
    let applied = super::off_engine(move || approve_files(&project, &planner, &draft)).await?;
    engine
        .call(move |workspace| {
            if workspace.root == root {
                workspace.revision_approved(&planner_id, &applied);
            }
        })
        .await
}

/// Cancel a run of a substep the proposed change would redo, replace or remove.
#[tauri::command]
#[specta::specta]
pub async fn cancel_obsolete_run(
    engine: State<'_, Engine>,
    card_id: String,
    run: String,
) -> Result<String, String> {
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    super::off_engine(move || cancel_run(&root, &card_id, &run)).await
}

fn approve_files(root: &Path, planner_id: &str, draft: &str) -> Result<AppliedRevision, String> {
    revision::approve_revision(root, planner_id, draft).map_err(|err| super::sentence(&err))
}

fn cancel_run(root: &Path, card_id: &str, run: &str) -> Result<String, String> {
    let record = record::list(root, card_id)
        .map_err(|err| err.to_string())?
        .into_iter()
        .find(|record| record.run == run)
        .ok_or_else(|| format!("Run {run} is not one of this substep's runs."))?;
    runner::cancel(root, &record).map_err(|err| super::sentence(&err))?;
    let what = format!("Cancelled run {run}: the change being reviewed makes it obsolete");
    decisions::by_researcher(root, Some(card_id), &what).map_err(|err| err.to_string())?;
    Ok(format!("Cancelled run {run}."))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{drafted_plan, project};
    use super::*;
    use rlab_core::project::plan::revision::{RevisionProposal, SubstepVerdict};
    use rlab_core::project::plan::{self, WorkflowManifest};
    use rlab_core::types::Verdict;

    /// The test project's workflow, approved.
    pub fn approved(workspace: &mut rlab_app::workspace::Workspace) -> WorkflowManifest {
        let planner = drafted_plan(workspace);
        let draft = plan::load_draft(&workspace.root, &planner)
            .unwrap()
            .unwrap()
            .revision;
        let manifest = plan::approve(&workspace.root, &planner, &draft).unwrap();
        workspace.plan_approved(&planner, &manifest);
        manifest
    }

    /// Redo the data substep; keep the run.
    pub fn redo_data() -> RevisionProposal {
        let mut workflow = super::super::testing::proposal();
        workflow.major_steps[0].substeps[0].summary = "As a notebook".to_string();
        let verdict = |substep: &str, verdict: Verdict, reason: &str| SubstepVerdict {
            substep: substep.to_string(),
            verdict,
            reason: reason.to_string(),
            replaced_by: Vec::new(),
        };
        RevisionProposal {
            summary: "Prepare the data in a notebook.".to_string(),
            workflow,
            verdicts: vec![
                verdict("data", Verdict::Redo, "Move it to notebooks/data.ipynb"),
                verdict("train", Verdict::Keep, ""),
            ],
            rules: Vec::new(),
        }
    }

    #[test]
    fn a_change_approved_from_an_older_draft_is_refused_in_plain_words() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        approved(&mut workspace);
        let planner = revision::start_revision(dir.path(), "Notebooks", Author::Researcher)
            .unwrap()
            .meta
            .id;
        revision::propose_revision(dir.path(), &planner, &redo_data()).unwrap();
        let refused = approve_files(dir.path(), &planner, "an older draft").unwrap_err();
        assert!(
            refused.starts_with("The change was revised after you reviewed it"),
            "{refused}"
        );
    }

    /// Mark a substep done, with agent activity in its trace.
    fn finish(root: &Path, manifest: &WorkflowManifest, substep: &str) {
        use rlab_core::project::trace::{self, TraceEvent, TraceKind};
        let project = rlab_core::project::Project::load(root).unwrap();
        let task = manifest.task_of(substep).unwrap();
        let mut card = project.card(task).unwrap().clone();
        card.meta.status = rlab_core::types::Status::Done;
        let path = rlab_core::project::layout::cards_dir(root).join(format!("{task}.md"));
        std::fs::write(path, card.render().unwrap()).unwrap();
        let event = TraceEvent::now(task, "work", TraceKind::StepDone);
        trace::append(&project.trace_path(task), &event).unwrap();
    }

    /// Both substeps done, and a change that redoes the data drafted. Returns the planner.
    fn drafted_change(
        workspace: &mut rlab_app::workspace::Workspace,
    ) -> (WorkflowManifest, String) {
        let manifest = approved(workspace);
        let root = workspace.root.clone();
        finish(&root, &manifest, "data");
        finish(&root, &manifest, "train");
        assert!(workspace.request_revision("Prepare the data in a notebook"));
        let planner = workspace.selection.card.clone().unwrap();
        revision::propose_revision(&root, &planner, &redo_data()).unwrap();
        workspace.reload();
        (manifest, planner)
    }

    fn review_of(
        workspace: &rlab_app::workspace::Workspace,
        planner: &str,
    ) -> super::super::review::PlanReview {
        let snapshot = super::super::revision_review::snapshot(workspace, planner).unwrap();
        super::super::revision_review::review(&snapshot, planner).unwrap()
    }

    #[test]
    fn the_review_shows_every_substep_marked_with_what_the_change_does() {
        use super::super::revision_review::SubstepChange;
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let (manifest, planner) = drafted_change(&mut workspace);
        let review = review_of(&workspace, &planner);
        assert!(review.is_revision);
        assert!(review.plan.is_none());
        let change = review.revision.unwrap();
        assert_eq!((change.from_revision, change.to_revision), (1, 2));
        assert_eq!((change.counts.redo, change.counts.out_of_date), (1, 1));
        assert_eq!(change.problem, None);
        let data = &change.major_steps[0].substeps[0];
        assert_eq!(data.change, SubstepChange::Redo);
        assert_eq!(data.reason, "Move it to notebooks/data.ipynb");
        assert_eq!(data.now.as_deref(), Some("Done"));
        assert!(data.rewired.is_none(), "its dependencies did not change");
        let train = &change.major_steps[1].substeps[0];
        assert_eq!(train.change_label, "Out of date");
        assert!(
            train.reason.starts_with("Built on “Prepare CIFAR-10”"),
            "{}",
            train.reason
        );
        assert_eq!(change.plan.substep_count, 2);
        assert_eq!(change.held, 0, "both substeps are done, so none is held");

        let run = record::RunRecord {
            run: "r1".into(),
            card: manifest.task_of("train").unwrap().into(),
            kind: rlab_core::types::RunKind::Full,
            target: "hpc".into(),
            started_ms: 1_000,
            job_id: Some("7".into()),
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        run.save(dir.path()).unwrap();
        let change = review_of(&workspace, &planner).revision.unwrap();
        assert_eq!(change.obsolete_runs.len(), 1);
        assert_eq!(change.obsolete_runs[0].change_label, "Out of date");
    }

    #[test]
    fn a_change_not_yet_drafted_says_the_planner_is_drafting_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        approved(&mut workspace);
        assert!(workspace.request_revision("Notebooks"));
        let planner = workspace.selection.card.clone().unwrap();
        let review = review_of(&workspace, &planner);
        assert!(review.is_revision && review.revision.is_none());
        // The stand-in agent may already have exited, so its state is not fixed here;
        // the wording for each state is checked on its own below.
        assert!(!review.planner.detail.contains("this plan"));
    }

    #[test]
    fn a_revision_planner_speaks_of_the_change_not_a_plan() {
        use super::super::planner::{PlannerState, PlannerStatus};
        use super::super::revision_review::revision_planner_status;
        let working = revision_planner_status(PlannerStatus {
            state: PlannerState::Working,
            headline: "Planning".to_string(),
            detail: "The planner is reading your request and the project. Its proposed workflow appears here for you to review. Nothing runs until you approve it.".to_string(),
        });
        assert_eq!(working.headline, "Drafting the change");
        assert!(
            working
                .detail
                .ends_with("as a diff of the workflow. Nothing changes until you approve it.")
        );
        let stopped = revision_planner_status(PlannerStatus {
            state: PlannerState::Stopped,
            headline: "The planner stopped before proposing a plan".to_string(),
            detail: "Start it again to have it draft the workflow, or discard this plan."
                .to_string(),
        });
        assert_eq!(
            stopped.headline,
            "The planner stopped before proposing the change"
        );
        assert_eq!(
            stopped.detail,
            "Start it again to have it draft the change, or discard it."
        );
    }

    #[test]
    fn while_a_change_is_drafted_another_cannot_be_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        approved(&mut workspace);
        let status = super::super::status_of(&workspace);
        assert_eq!(status.revise_blocked, None);
        assert_eq!(status.workflow_revision, Some(1));
        assert!(workspace.request_revision("Notebooks"));
        let status = super::super::status_of(&workspace);
        assert!(status.revising.is_some());
        let blocked = status.revise_blocked.unwrap();
        assert!(
            blocked.starts_with("A change is already being drafted"),
            "{blocked}"
        );
    }

    #[test]
    fn a_note_on_a_change_reaches_its_planner() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let (_, planner) = drafted_change(&mut workspace);
        let workflow = super::super::revision_review::changed_workflow(&workspace, &planner)
            .unwrap()
            .unwrap();
        assert_eq!(workflow.major_steps[0].substeps[0].summary, "As a notebook");
    }

    #[test]
    fn a_note_can_name_a_substep_the_change_takes_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        approved(&mut workspace);
        let mut change = redo_data();
        change.workflow.major_steps.pop();
        change.verdicts[1] = SubstepVerdict {
            substep: "train".to_string(),
            verdict: Verdict::Remove,
            reason: "No training in this project after all".to_string(),
            replaced_by: Vec::new(),
        };
        assert!(workspace.request_revision("Drop the training"));
        let planner = workspace.selection.card.clone().unwrap();
        revision::propose_revision(dir.path(), &planner, &change).unwrap();
        let workflow = super::super::revision_review::changed_workflow(&workspace, &planner)
            .unwrap()
            .unwrap();
        let taken_out = workflow.major_steps.last().unwrap();
        assert_eq!(taken_out.title, "Taken out of the workflow");
        assert_eq!(taken_out.substeps[0].title, "Train the baseline");
    }

    #[test]
    fn approving_gives_the_workflow_its_next_revision() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let (_, planner) = drafted_change(&mut workspace);
        let draft = revision::load_draft(dir.path(), &planner)
            .unwrap()
            .unwrap()
            .revision;
        let applied = approve_files(dir.path(), &planner, &draft).unwrap();
        workspace.revision_approved(&planner, &applied);
        assert_eq!(workspace.workflow.as_ref().unwrap().revision, 2);
        assert_eq!(super::super::status_of(&workspace).revising, None);
    }

    #[test]
    fn cancelling_a_run_that_is_not_the_substeps_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let refused = cancel_run(dir.path(), "e0002-train", "r9").unwrap_err();
        assert_eq!(refused, "Run r9 is not one of this substep's runs.");
    }
}
