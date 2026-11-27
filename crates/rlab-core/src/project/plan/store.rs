//! Where plans live: the planner's unapproved draft (`research/.rlab/plans/<planner>.json`)
//! and the approved workflow's manifest (`research/workflow.json`).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::proposal::{Proposal, Substep};
use crate::error::{Error, Result};
use crate::fsutil;
use crate::project::Project;
use crate::project::card::Status;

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
}

pub fn draft_path(root: &Path, planner_id: &str) -> PathBuf {
    root.join("research/.rlab/plans")
        .join(format!("{planner_id}.json"))
}

pub fn manifest_path(root: &Path) -> PathBuf {
    root.join("research/workflow.json")
}

fn revision_of(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Save a validated proposal as the planner's draft. Returns its revision.
pub fn save_draft(root: &Path, planner_id: &str, proposal: &Proposal) -> Result<String> {
    proposal.validate()?;
    let path = draft_path(root, planner_id);
    let bytes = serde_json::to_vec_pretty(proposal).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    fsutil::write_atomic(&path, &bytes)?;
    Ok(revision_of(&bytes))
}

pub fn load_draft(root: &Path, planner_id: &str) -> Result<Option<Draft>> {
    let path = draft_path(root, planner_id);
    let Some(text) = fsutil::read_optional(&path)? else {
        return Ok(None);
    };
    let proposal: Proposal = serde_json::from_str(&text).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    proposal.validate().map_err(|err| err.in_file(&path))?;
    Ok(Some(Draft {
        proposal,
        revision: revision_of(text.as_bytes()),
    }))
}

pub fn remove_draft(root: &Path, planner_id: &str) -> Result<()> {
    fsutil::remove_if_present(&draft_path(root, planner_id))
}

pub fn save_manifest(root: &Path, manifest: &WorkflowManifest) -> Result<()> {
    manifest.validate()?;
    fsutil::write_json(&manifest_path(root), manifest)
}

pub fn load_manifest(root: &Path) -> Result<Option<WorkflowManifest>> {
    let path = manifest_path(root);
    let Some(manifest) = fsutil::read_json::<WorkflowManifest>(&path)? else {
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
        Ok(())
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
        };
        assert!(manifest.validate().is_err());
    }
}
