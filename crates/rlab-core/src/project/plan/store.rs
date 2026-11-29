//! Where plans live: the planner's unapproved draft (`research/.rlab/plans/<planner>.json`)
//! and the approved workflow's manifest (`research/workflow.json`).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::proposal::{Proposal, Substep};
use crate::error::{Error, Result};
use crate::project::Project;

use crate::types::{ChangeKind, Status, Verdict};
use crate::util::{fs, hash};

/// A proposal and the revision it was saved as. Approval names the revision the
/// researcher reviewed, so a newer proposal is never approved by accident.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub proposal: Proposal,
    pub revision: String,
}

/// The approved workflow: the proposal, and which task carries out each substep.
/// Tasks are an execution detail; the studio shows the workflow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowManifest {
    pub id: String,
    pub prompt: String,
    pub proposal: Proposal,
    /// Substep id → task (card) id.
    #[serde(rename = "cards")]
    pub tasks: BTreeMap<String, String>,
    /// 1 when first approved; each approved revision adds one. Manifests written before
    /// revisions existed are revision 1.
    #[serde(default = "first_revision")]
    pub revision: u32,
    /// Substeps that earlier revisions replaced or removed. Their tasks are kept (marked
    /// abandoned) so their history and runs stay readable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retired: Vec<RetiredSubstep>,
    /// The latest change a revision made to each current substep, by substep id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub changes: BTreeMap<String, ChangeRecord>,
}

pub fn first_revision() -> u32 {
    1
}

/// A substep a revision took out of the workflow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetiredSubstep {
    pub substep: String,
    pub title: String,
    pub task: String,
    /// The revision that took it out.
    pub revision: u32,
    pub verdict: Verdict,
    pub reason: String,
    /// The new substeps that supersede it, for a replaced one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaced_by: Vec<String>,
}

/// What a revision did to a substep that is still in the workflow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeRecord {
    pub revision: u32,
    pub change: ChangeKind,
    /// For a redo, what to change; for an out-of-date substep, what changed upstream.
    pub note: String,
}

pub fn draft_path(root: &Path, planner_id: &str) -> PathBuf {
    crate::project::layout::plans_dir(root).join(format!("{planner_id}.json"))
}

pub fn manifest_path(root: &Path) -> PathBuf {
    crate::project::layout::workflow_path(root)
}

/// Save a validated proposal as the planner's draft. Returns its revision.
pub fn save_draft(root: &Path, planner_id: &str, proposal: &Proposal) -> Result<String> {
    proposal.validate()?;
    let path = draft_path(root, planner_id);
    let bytes = serde_json::to_vec_pretty(proposal).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    fs::write_atomic(&path, &bytes)?;
    Ok(hash::revision(&bytes))
}

pub fn load_draft(root: &Path, planner_id: &str) -> Result<Option<Draft>> {
    let path = draft_path(root, planner_id);
    let Some(text) = fs::read_optional(&path)? else {
        return Ok(None);
    };
    let proposal: Proposal = serde_json::from_str(&text).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    proposal.validate().map_err(|err| err.in_file(&path))?;
    Ok(Some(Draft {
        proposal,
        revision: hash::revision(text.as_bytes()),
    }))
}

pub fn remove_draft(root: &Path, planner_id: &str) -> Result<()> {
    fs::remove_if_present(&draft_path(root, planner_id))
}

pub fn save_manifest(root: &Path, manifest: &WorkflowManifest) -> Result<()> {
    manifest.validate()?;
    fs::write_json(&manifest_path(root), manifest)
}

/// The revision of the approved workflow, or 1 when there is none: what a run started
/// now is recorded under.
pub fn current_revision(root: &Path) -> u32 {
    load_manifest(root)
        .ok()
        .flatten()
        .map_or(first_revision(), |manifest| manifest.revision)
}

pub fn load_manifest(root: &Path) -> Result<Option<WorkflowManifest>> {
    let path = manifest_path(root);
    let Some(manifest) = fs::read_json::<WorkflowManifest>(&path)? else {
        return Ok(None);
    };
    manifest.validate().map_err(|err| err.in_file(&path))?;
    Ok(Some(manifest))
}

impl WorkflowManifest {
    /// The proposal is valid and every substep has exactly one task.
    pub fn validate(&self) -> Result<()> {
        self.proposal.validate()?;
        let substeps: HashSet<&str> = self
            .proposal
            .substeps()
            .map(|(_, substep)| substep.id.as_str())
            .collect();
        let mapped: HashSet<&str> = self.tasks.keys().map(String::as_str).collect();
        if substeps != mapped {
            return Err(Error::Config(
                "the workflow's tasks do not match its substeps".to_string(),
            ));
        }
        let tasks: HashSet<&String> = self.tasks.values().collect();
        if tasks.len() != self.tasks.len() {
            return Err(Error::Config("two substeps share one task".to_string()));
        }
        if self.retired.iter().any(|old| tasks.contains(&old.task)) {
            return Err(Error::Config(
                "a retired substep's task is still in the workflow".to_string(),
            ));
        }
        Ok(())
    }

    /// The first workflow revision whose results count for `task`: runs started under an
    /// earlier one came before the task was redone, made out of date, or retired.
    pub fn results_count_from(&self, task: &str) -> u32 {
        if let Some(retired) = self.retired_task(task) {
            return retired.revision;
        }
        self.tasks
            .iter()
            .find(|(_, id)| *id == task)
            .and_then(|(substep, _)| self.changes.get(substep))
            .filter(|change| change.change.supersedes_results())
            .map_or(first_revision(), |change| change.revision)
    }

    /// The retired substep `task` carried out, if a revision took it out.
    pub fn retired_task(&self, task: &str) -> Option<&RetiredSubstep> {
        self.retired.iter().find(|old| old.task == task)
    }

    pub fn task_of(&self, substep_id: &str) -> Option<&str> {
        self.tasks.get(substep_id).map(String::as_str)
    }

    pub fn substep_of_task(&self, task_id: &str) -> Option<&Substep> {
        let (substep_id, _) = self.tasks.iter().find(|(_, task)| *task == task_id)?;
        self.proposal.substep(substep_id)
    }

    /// Substeps whose task has passed its check.
    pub fn completed(&self, project: &Project) -> HashSet<String> {
        self.substeps_with_status(project, &[Status::Done])
    }

    /// Substeps that will never run again: done, or abandoned by the researcher.
    pub fn settled(&self, project: &Project) -> HashSet<String> {
        self.substeps_with_status(project, &[Status::Done, Status::Abandoned])
    }

    fn substeps_with_status(&self, project: &Project, statuses: &[Status]) -> HashSet<String> {
        self.tasks
            .iter()
            .filter(|(_, task)| {
                project
                    .card(task)
                    .is_some_and(|card| statuses.contains(&card.meta.status))
            })
            .map(|(substep, _)| substep.clone())
            .collect()
    }

    pub fn is_finished(&self, project: &Project) -> bool {
        self.settled(project).len() == self.tasks.len()
    }

    /// Prerequisites of `substep_id` that have not passed their checks yet.
    pub fn waiting_on(&self, project: &Project, substep_id: &str) -> Vec<String> {
        let completed = self.completed(project);
        self.proposal
            .substep(substep_id)
            .map(|substep| {
                substep
                    .depends_on
                    .iter()
                    .filter(|dep| !completed.contains(*dep))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Substeps not yet done whose prerequisites have all passed.
    pub fn ready_substeps<'a>(
        &'a self,
        completed: &'a HashSet<String>,
    ) -> impl Iterator<Item = &'a Substep> {
        self.proposal
            .substeps()
            .map(|(_, substep)| substep)
            .filter(move |substep| {
                !completed.contains(&substep.id)
                    && substep.depends_on.iter().all(|dep| completed.contains(dep))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::proposal::tests::{proposal, substep};
    use super::*;

    #[test]
    fn a_saved_draft_loads_with_the_same_revision() {
        let dir = tempfile::tempdir().unwrap();
        let plan = proposal(vec![substep("a", &[])]);
        let revision = save_draft(dir.path(), "f0001-plan", &plan).unwrap();
        let draft = load_draft(dir.path(), "f0001-plan").unwrap().unwrap();
        assert_eq!(draft.revision, revision);
        assert_eq!(draft.proposal, plan);
    }

    #[test]
    fn changing_the_draft_changes_its_revision() {
        let dir = tempfile::tempdir().unwrap();
        let first = save_draft(dir.path(), "p", &proposal(vec![substep("a", &[])])).unwrap();
        let second = save_draft(dir.path(), "p", &proposal(vec![substep("b", &[])])).unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn manifest_with_a_missing_task_is_invalid() {
        let manifest = WorkflowManifest {
            id: "workflow-x".to_string(),
            prompt: String::new(),
            proposal: proposal(vec![substep("a", &[]), substep("b", &[])]),
            tasks: BTreeMap::from([("a".to_string(), "f0002-a".to_string())]),
            revision: 1,
            retired: Vec::new(),
            changes: BTreeMap::new(),
        };
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn a_manifest_from_before_revisions_reads_as_revision_one() {
        let json = r#"{"id":"workflow-x","prompt":"","proposal":{"title":"T","kind":"experiment","phases":[{"id":"m","title":"M","substeps":[{"id":"a","title":"A","kind":"work","depends_on":[]}]}]},"cards":{"a":"f0002-a"}}"#;
        let manifest: WorkflowManifest = serde_json::from_str(json).unwrap();
        assert_eq!(manifest.revision, 1);
        assert!(manifest.retired.is_empty());
        assert_eq!(manifest.results_count_from("f0002-a"), 1);
    }

    #[test]
    fn results_count_from_the_revision_that_redid_or_retired_a_task() {
        let mut manifest = WorkflowManifest {
            id: "workflow-x".to_string(),
            prompt: String::new(),
            proposal: proposal(vec![substep("a", &[]), substep("b", &["a"])]),
            tasks: BTreeMap::from([
                ("a".to_string(), "f0002-a".to_string()),
                ("b".to_string(), "f0003-b".to_string()),
            ]),
            revision: 3,
            retired: vec![RetiredSubstep {
                substep: "old".to_string(),
                title: "Old".to_string(),
                task: "f0001-old".to_string(),
                revision: 2,
                verdict: Verdict::Remove,
                reason: "not needed".to_string(),
                replaced_by: Vec::new(),
            }],
            changes: BTreeMap::new(),
        };
        manifest.changes.insert(
            "a".to_string(),
            ChangeRecord {
                revision: 3,
                change: ChangeKind::Redo,
                note: "use notebooks".to_string(),
            },
        );
        assert_eq!(manifest.results_count_from("f0002-a"), 3);
        assert_eq!(manifest.results_count_from("f0003-b"), 1);
        assert_eq!(manifest.results_count_from("f0001-old"), 2);
        assert!(manifest.validate().is_ok());
    }
}
