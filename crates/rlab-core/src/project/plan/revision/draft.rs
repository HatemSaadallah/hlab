//! A proposed change to the approved workflow, as the revision planner submits it: the
//! whole workflow after the change, one verdict for every substep the workflow has now,
//! and any rule files to edit. Assay checks it against the approved manifest before the
//! researcher sees it, and again when it is approved.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::super::proposal::{Proposal, Substep};
use super::super::store::WorkflowManifest;
use crate::error::{Error, Result};
use crate::types::Verdict;
use crate::util::{fs, hash};

/// Project rule files a revision may add to. Anything else is work for a substep.
const RULE_FILES: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionProposal {
    /// What changes and why, for the researcher.
    pub summary: String,
    /// The whole workflow after the change. Kept and redone substeps keep their ids.
    pub workflow: Proposal,
    /// One for every substep of the approved workflow.
    pub verdicts: Vec<SubstepVerdict>,
    #[serde(default)]
    pub rules: Vec<RuleChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubstepVerdict {
    pub substep: String,
    pub verdict: Verdict,
    /// Why. For a redo it is also the change note its agent is given.
    #[serde(default)]
    pub reason: String,
    /// The new substeps that supersede a replaced one.
    #[serde(default)]
    pub replaced_by: Vec<String>,
}

/// Text added to the end of a project rule file when the revision is approved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleChange {
    /// Project-relative path, e.g. `AGENTS.md`.
    pub file: String,
    /// What changes, in one sentence for the review.
    pub change: String,
    /// The Markdown added to the file.
    pub text: String,
}

/// A saved revision draft: what it was drafted against, and the revision (a hash of
/// the file) the researcher reviews and approves.
#[derive(Debug, Clone, PartialEq)]
pub struct RevisionDraft {
    pub workflow_id: String,
    pub base_revision: u32,
    pub proposal: RevisionProposal,
    pub revision: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftFile {
    workflow_id: String,
    base_revision: u32,
    proposal: RevisionProposal,
}

pub fn draft_path(root: &Path, planner_id: &str) -> PathBuf {
    crate::project::layout::plans_dir(root).join(format!("{planner_id}.revision.json"))
}

/// Save a proposal drafted against `manifest`. Returns the draft's revision.
pub fn save_draft(
    root: &Path,
    planner_id: &str,
    manifest: &WorkflowManifest,
    proposal: &RevisionProposal,
) -> Result<String> {
    validate(proposal, manifest)?;
    let path = draft_path(root, planner_id);
    let file = DraftFile {
        workflow_id: manifest.id.clone(),
        base_revision: manifest.revision,
        proposal: proposal.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    fs::write_atomic(&path, &bytes)?;
    Ok(hash::revision(&bytes))
}

pub fn load_draft(root: &Path, planner_id: &str) -> Result<Option<RevisionDraft>> {
    let path = draft_path(root, planner_id);
    let Some(text) = fs::read_optional(&path)? else {
        return Ok(None);
    };
    let file: DraftFile = serde_json::from_str(&text).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    Ok(Some(RevisionDraft {
        workflow_id: file.workflow_id,
        base_revision: file.base_revision,
        proposal: file.proposal,
        revision: hash::revision(text.as_bytes()),
    }))
}

pub fn remove_draft(root: &Path, planner_id: &str) -> Result<()> {
    fs::remove_if_present(&draft_path(root, planner_id))
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Config(message.into())
}

/// Every rule a revision must satisfy against the workflow it changes.
pub fn validate(proposal: &RevisionProposal, manifest: &WorkflowManifest) -> Result<()> {
    proposal.workflow.validate()?;
    if proposal.summary.trim().is_empty() {
        return Err(invalid(
            "say in the summary what the revision changes and why",
        ));
    }
    let verdicts = verdicts_by_substep(proposal, manifest)?;
    let new_ids = new_substeps(proposal, manifest);
    for (id, verdict) in &verdicts {
        check_verdict(proposal, manifest, id, verdict, &new_ids)?;
    }
    for id in &new_ids {
        if let Some(old) = manifest.retired.iter().find(|old| &old.substep == id) {
            return Err(invalid(format!(
                "substep id `{id}` belonged to a substep retired in revision {}; choose another id",
                old.revision
            )));
        }
    }
    for rule in &proposal.rules {
        check_rule(rule)?;
    }
    // Moving kept substeps (their prerequisites, their grouping) is a change too.
    let changes_something = proposal.workflow != manifest.proposal
        || !proposal.rules.is_empty()
        || verdicts.values().any(|v| v.verdict != Verdict::Keep);
    if !changes_something {
        return Err(invalid(
            "the revision keeps every substep and adds nothing, so it changes nothing",
        ));
    }
    Ok(())
}

/// The verdicts by substep id: exactly one for every substep the workflow has now.
fn verdicts_by_substep<'a>(
    proposal: &'a RevisionProposal,
    manifest: &WorkflowManifest,
) -> Result<HashMap<&'a str, &'a SubstepVerdict>> {
    let mut verdicts = HashMap::new();
    for verdict in &proposal.verdicts {
        if manifest.proposal.substep(&verdict.substep).is_none() {
            return Err(invalid(format!(
                "there is a verdict for `{}`, which is not a substep of the approved workflow",
                verdict.substep
            )));
        }
        if verdicts.insert(verdict.substep.as_str(), verdict).is_some() {
            return Err(invalid(format!(
                "substep `{}` has two verdicts",
                verdict.substep
            )));
        }
    }
    let missing: Vec<&str> = manifest
        .proposal
        .substeps()
        .map(|(_, substep)| substep.id.as_str())
        .filter(|id| !verdicts.contains_key(id))
        .collect();
    if !missing.is_empty() {
        return Err(invalid(format!(
            "give every substep of the approved workflow a verdict; missing: {}",
            missing.join(", ")
        )));
    }
    Ok(verdicts)
}

/// Substeps of the revised workflow that the approved one does not have.
pub fn new_substeps(proposal: &RevisionProposal, manifest: &WorkflowManifest) -> HashSet<String> {
    proposal
        .workflow
        .substeps()
        .map(|(_, substep)| substep.id.clone())
        .filter(|id| manifest.proposal.substep(id).is_none())
        .collect()
}

fn check_verdict(
    proposal: &RevisionProposal,
    manifest: &WorkflowManifest,
    id: &str,
    verdict: &SubstepVerdict,
    new_ids: &HashSet<String>,
) -> Result<()> {
    let name = verdict.verdict.name();
    let revised = proposal.workflow.substep(id);
    match (verdict.verdict.stays(), revised) {
        (true, None) => {
            return Err(invalid(format!(
                "substep `{id}` is marked {name} but is not in the revised workflow"
            )));
        }
        (false, Some(_)) => {
            return Err(invalid(format!(
                "substep `{id}` is marked {name} but is still in the revised workflow"
            )));
        }
        _ => {}
    }
    if verdict.verdict != Verdict::Keep && verdict.reason.trim().is_empty() {
        return Err(invalid(format!("say why substep `{id}` is marked {name}")));
    }
    if verdict.verdict == Verdict::Replace {
        if verdict.replaced_by.is_empty() {
            return Err(invalid(format!(
                "substep `{id}` is replaced; name the new substeps that replace it"
            )));
        }
        if let Some(other) = verdict
            .replaced_by
            .iter()
            .find(|new| !new_ids.contains(*new))
        {
            return Err(invalid(format!(
                "substep `{id}` is replaced by `{other}`, which is not a new substep"
            )));
        }
    } else if !verdict.replaced_by.is_empty() {
        return Err(invalid(format!(
            "only a replaced substep names what replaces it, not `{id}`"
        )));
    }
    if verdict.verdict == Verdict::Keep
        && let (Some(before), Some(after)) = (manifest.proposal.substep(id), revised)
        && !same_work(before, after)
    {
        return Err(invalid(format!(
            "substep `{id}` is kept but its work changed; mark it redo with a note on what to change, or keep it as it was"
        )));
    }
    Ok(())
}

/// The same work, apart from what it waits on and how long it is expected to take.
fn same_work(before: &Substep, after: &Substep) -> bool {
    let plain = |substep: &Substep| Substep {
        depends_on: Vec::new(),
        estimate_minutes: None,
        ..substep.clone()
    };
    plain(before) == plain(after)
}

fn check_rule(rule: &RuleChange) -> Result<()> {
    let path = Path::new(&rule.file);
    let inside = !rule.file.trim().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    let named = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| RULE_FILES.contains(&name));
    let hidden = path.components().any(
        |part| matches!(part, Component::Normal(name) if name.to_string_lossy().starts_with('.')),
    );
    if !inside || !named || hidden {
        return Err(invalid(format!(
            "rule change `{}`: only a project AGENTS.md or CLAUDE.md can be changed this way",
            rule.file
        )));
    }
    if rule.change.trim().is_empty() || rule.text.trim().is_empty() {
        return Err(invalid(format!(
            "rule change to `{}` needs a one-line description and the text to add",
            rule.file
        )));
    }
    Ok(())
}
