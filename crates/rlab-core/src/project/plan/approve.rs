//! Approving a reviewed plan: every substep becomes a task, the workflow manifest is
//! written, and the planner is retired. It happens under the project lock as one
//! transaction: on any failure every change is undone, and a failed undo is reported
//! with the files it left behind.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::generate::{self, TaskContext};
use super::planning::{ensure_no_active_workflow, is_planner, planner_playbook_id};
use super::proposal::Proposal;
use super::store::{self, WorkflowManifest};
use crate::error::{Error, Result};
use crate::project::scaffold::next_card_number;
use crate::project::trace::{self, TraceEvent, TraceKind};
use crate::project::{Project, decisions};
use crate::util::fs;
use crate::util::text::slug;

/// Approve the planner's draft, if it is still the `reviewed_revision` the researcher saw.
pub fn approve(root: &Path, planner_id: &str, reviewed_revision: &str) -> Result<WorkflowManifest> {
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let project = Project::load(root)?;
    ensure_no_active_workflow(root, &project)?;
    let planner = project
        .card(planner_id)
        .ok_or_else(|| Error::UnknownCard(planner_id.to_string()))?;
    if !is_planner(planner) {
        return Err(Error::Config(format!(
            "`{planner_id}` is not a plan awaiting approval"
        )));
    }
    let draft = store::load_draft(root, planner_id)?
        .ok_or_else(|| Error::Config("the planner has not proposed a workflow yet".to_string()))?;
    if draft.revision != reviewed_revision {
        return Err(Error::Config(
            "the plan changed after you reviewed it; review the new version before approving"
                .to_string(),
        ));
    }
    let manifest = WorkflowManifest {
        id: format!("workflow-{planner_id}"),
        prompt: planner.body.clone(),
        tasks: allocate_task_ids(&project, &draft.proposal),
        proposal: draft.proposal,
    };
    let mut transaction = Transaction::default();
    if let Err(cause) = apply(root, &project, planner_id, &manifest, &mut transaction) {
        return Err(transaction.roll_back(cause));
    }
    let what = format!(
        "Approved the workflow “{}” (revision {reviewed_revision}); {} substeps created as tasks",
        manifest.proposal.title,
        manifest.tasks.len()
    );
    decisions::by_researcher(root, None, &what)?;
    Ok(manifest)
}

/// A fresh task id for every substep, numbered after every existing card.
fn allocate_task_ids(project: &Project, proposal: &Proposal) -> BTreeMap<String, String> {
    let prefix = generate::task_kind(proposal.kind).id_prefix();
    let mut number = next_card_number(project);
    let mut tasks = BTreeMap::new();
    for (_, substep) in proposal.substeps() {
        loop {
            let id = format!("{prefix}{number:04}-{}", slug(&substep.title));
            number += 1;
            let taken = project.card(&id).is_some() || project.trace_path(&id).exists();
            if !taken {
                tasks.insert(substep.id.clone(), id);
                break;
            }
        }
    }
    tasks
}

fn apply(
    root: &Path,
    project: &Project,
    planner_id: &str,
    manifest: &WorkflowManifest,
    transaction: &mut Transaction,
) -> Result<()> {
    let research = project.research_dir();
    let context = TaskContext {
        workflow_id: &manifest.id,
        prompt: &manifest.prompt,
        proposal: &manifest.proposal,
        tasks: &manifest.tasks,
    };
    for (major, substep) in manifest.proposal.substeps() {
        let task_id = &manifest.tasks[&substep.id];
        let playbook = generate::task_playbook(task_id, major, substep);
        let playbook_text =
            toml::to_string_pretty(&playbook).map_err(|err| Error::Config(err.to_string()))?;
        transaction.create(
            &crate::project::playbook::generated_path(&research, &playbook.id),
            &playbook_text,
        )?;
        let card = generate::task_card(&context, task_id, &playbook, major, substep);
        transaction.create(
            &research.join("cards").join(format!("{task_id}.md")),
            &card.render()?,
        )?;
        let entered = TraceEvent::now(task_id, generate::WORK_STEP, TraceKind::StepEntered);
        transaction.create(&project.trace_path(task_id), &trace_line(&entered)?)?;
    }
    retire_planner(root, project, planner_id, &manifest.id, transaction)?;
    let manifest_text = serde_json::to_string_pretty(manifest).map_err(|source| Error::Json {
        path: store::manifest_path(root),
        source,
    })?;
    manifest.validate()?;
    transaction.replace(&store::manifest_path(root), manifest_text.as_bytes())
}

/// The planner's card, playbook, draft and session go; its trace becomes the workflow's
/// planning history.
fn retire_planner(
    root: &Path,
    project: &Project,
    planner_id: &str,
    workflow_id: &str,
    transaction: &mut Transaction,
) -> Result<()> {
    let research = project.research_dir();
    let planning_trace = trace::read(&project.trace_path(planner_id))?;
    let mut history = String::new();
    for mut event in planning_trace {
        event.card = workflow_id.to_string();
        history.push_str(&trace_line(&event)?);
    }
    transaction.create(&project.trace_path(workflow_id), &history)?;
    transaction.remove(&project.trace_path(planner_id))?;
    transaction.remove(&research.join("cards").join(format!("{planner_id}.md")))?;
    transaction.remove(&crate::project::playbook::generated_path(
        &research,
        &planner_playbook_id(planner_id),
    ))?;
    transaction.remove(&store::draft_path(root, planner_id))?;
    let sessions = crate::agent::registry::path(root);
    if sessions.exists() {
        let mut all = crate::agent::registry::load(root)?;
        all.remove(planner_id);
        all.remove(&crate::agent::registry::codex_key(planner_id));
        all.remove(&crate::agent::registry::agy_key(planner_id));
        let text = serde_json::to_vec_pretty(&all).map_err(|source| Error::Json {
            path: sessions.clone(),
            source,
        })?;
        transaction.replace(&sessions, &text)?;
    }
    Ok(())
}

fn trace_line(event: &TraceEvent) -> Result<String> {
    let mut line =
        serde_json::to_string(event).map_err(|source| Error::Trace { line: 0, source })?;
    line.push('\n');
    Ok(line)
}

/// Every file change made during approval, so all of them can be undone.
#[derive(Default)]
struct Transaction {
    created: Vec<PathBuf>,
    /// Files replaced or removed, with what they held before (`None`: did not exist).
    previous: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Transaction {
    fn create(&mut self, path: &Path, text: &str) -> Result<()> {
        if !fs::create_new(path, text)? {
            return Err(Error::Config(format!("{} already exists", path.display())));
        }
        self.created.push(path.to_path_buf());
        Ok(())
    }

    fn replace(&mut self, path: &Path, bytes: &[u8]) -> Result<()> {
        self.remember(path)?;
        fs::write_atomic(path, bytes)
    }

    fn remove(&mut self, path: &Path) -> Result<()> {
        self.remember(path)?;
        fs::remove_if_present(path)
    }

    fn remember(&mut self, path: &Path) -> Result<()> {
        let before = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(source) => {
                return Err(Error::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        self.previous.push((path.to_path_buf(), before));
        Ok(())
    }

    /// Undo everything, newest first. Returns `cause`, or `RollbackFailed` listing what
    /// could not be undone.
    fn roll_back(self, cause: Error) -> Error {
        let mut leftovers = Vec::new();
        for (path, before) in self.previous.into_iter().rev() {
            let undone = match before {
                Some(bytes) => fs::write_atomic(&path, &bytes),
                None => fs::remove_if_present(&path),
            };
            if undone.is_err() {
                leftovers.push(path);
            }
        }
        for path in self.created.into_iter().rev() {
            if fs::remove_if_present(&path).is_err() {
                leftovers.push(path);
            }
        }
        if leftovers.is_empty() {
            cause
        } else {
            Error::RollbackFailed {
                cause: Box::new(cause),
                leftovers,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::planning::start_planning;
    use super::super::proposal::tests::{proposal, substep};
    use super::*;

    fn planned(dir: &Path) -> (String, String) {
        let planner = start_planning(dir, "Compare two learning rates").unwrap();
        let plan = proposal(vec![substep("data", &[]), substep("train", &["data"])]);
        let revision = store::save_draft(dir, &planner.meta.id, &plan).unwrap();
        (planner.meta.id, revision)
    }

    #[test]
    fn approval_creates_one_task_per_substep_and_retires_the_planner() {
        let dir = tempfile::tempdir().unwrap();
        let (planner, revision) = planned(dir.path());
        let manifest = approve(dir.path(), &planner, &revision).unwrap();
        let project = Project::load(dir.path()).unwrap();
        assert_eq!(manifest.tasks.len(), 2);
        assert!(
            manifest
                .tasks
                .values()
                .all(|task| project.card(task).is_some())
        );
        assert!(project.card(&planner).is_none());
        assert!(project.trace_path(&manifest.id).exists());
        assert_eq!(store::load_manifest(dir.path()).unwrap(), Some(manifest));
    }

    #[test]
    fn approval_retires_both_claude_and_codex_planner_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let (planner, revision) = planned(dir.path());
        crate::agent::registry::save_claude_session(dir.path(), &planner, "plan-session").unwrap();
        crate::agent::registry::save_codex_thread(dir.path(), &planner, "thr_plan").unwrap();
        approve(dir.path(), &planner, &revision).unwrap();
        let sessions = crate::agent::registry::load(dir.path()).unwrap();
        assert!(!sessions.contains_key(&planner));
        assert!(!sessions.contains_key(&crate::agent::registry::codex_key(&planner)));
    }

    #[test]
    fn a_plan_changed_after_review_is_not_approved() {
        let dir = tempfile::tempdir().unwrap();
        let (planner, reviewed) = planned(dir.path());
        store::save_draft(dir.path(), &planner, &proposal(vec![substep("other", &[])])).unwrap();
        let error = approve(dir.path(), &planner, &reviewed)
            .unwrap_err()
            .to_string();
        assert!(error.contains("changed after you reviewed"), "{error}");
        assert!(store::load_manifest(dir.path()).unwrap().is_none());
    }

    #[test]
    fn dependent_tasks_name_their_prerequisites_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let (planner, revision) = planned(dir.path());
        let manifest = approve(dir.path(), &planner, &revision).unwrap();
        let project = Project::load(dir.path()).unwrap();
        let train = project.card(&manifest.tasks["train"]).unwrap();
        assert!(
            train
                .body
                .contains(&format!("task `{}`", manifest.tasks["data"]))
        );
    }

    #[test]
    fn a_failed_approval_leaves_the_project_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let (planner, revision) = planned(dir.path());
        let project = Project::load(dir.path()).unwrap();
        let tasks = allocate_task_ids(
            &project,
            &store::load_draft(dir.path(), &planner)
                .unwrap()
                .unwrap()
                .proposal,
        );
        let blocker = project
            .research_dir()
            .join("cards")
            .join(format!("{}.md", tasks["train"]));
        std::fs::write(&blocker, "in the way").unwrap();
        assert!(approve(dir.path(), &planner, &revision).is_err());
        let after = Project::load(dir.path());
        assert!(store::load_manifest(dir.path()).unwrap().is_none());
        assert!(store::load_draft(dir.path(), &planner).unwrap().is_some());
        assert!(after.is_err() || after.unwrap().card(&planner).is_some());
        assert!(
            !project
                .research_dir()
                .join("cards")
                .join(format!("{}.md", tasks["data"]))
                .exists()
        );
    }
}
