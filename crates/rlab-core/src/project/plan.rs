//! Unapproved, per-project workflow proposals and their approved execution map.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::Kind;
use crate::project::playbook::{Playbook, Step, StepKind};

const MAX_PHASES: usize = 12;
const MAX_SUBSTEPS: usize = 24;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanProposal {
    pub title: String,
    pub kind: Kind,
    #[serde(default)]
    pub summary: String,
    pub phases: Vec<PlanPhase>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanPhase {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub substeps: Vec<PlanSubstep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanSubstep {
    pub id: String,
    pub title: String,
    pub kind: StepKind,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub produces: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub ask: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent: Option<String>,
}

/// The approved workflow's mapping from planned substeps to executable task cards.
/// Cards remain an execution detail; the studio presents this grouped workflow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workflow {
    pub id: String,
    pub prompt: String,
    pub proposal: PlanProposal,
    pub cards: BTreeMap<String, String>,
}

impl PlanProposal {
    pub fn validate(&self) -> Result<()> {
        if self.title.trim().is_empty() {
            return Err(Error::Config("a workflow needs a title".to_string()));
        }
        if self.title.chars().count() > 120 {
            return Err(Error::Config(
                "the proposed workflow title must be 120 characters or fewer".to_string(),
            ));
        }
        if !(1..=MAX_PHASES).contains(&self.phases.len()) {
            return Err(Error::Config(format!(
                "a workflow needs 1 to {MAX_PHASES} major steps"
            )));
        }

        let mut phase_ids = HashSet::new();
        let mut substeps = HashMap::new();
        let mut count = 0;
        for phase in &self.phases {
            if !valid_id(&phase.id) || !phase_ids.insert(phase.id.as_str()) {
                return Err(Error::Config(format!(
                    "major-step id `{}` must be unique and use only letters, digits, - or _",
                    phase.id
                )));
            }
            if phase.title.trim().is_empty() {
                return Err(Error::Config(format!(
                    "major step `{}` needs a title",
                    phase.id
                )));
            }
            if phase.substeps.is_empty() {
                return Err(Error::Config(format!(
                    "major step `{}` needs at least one substep",
                    phase.id
                )));
            }
            for substep in &phase.substeps {
                count += 1;
                if !valid_id(&substep.id) || substeps.insert(substep.id.as_str(), substep).is_some()
                {
                    return Err(Error::Config(format!(
                        "substep id `{}` must be unique and use only letters, digits, - or _",
                        substep.id
                    )));
                }
                if substep.title.trim().is_empty() {
                    return Err(Error::Config(format!(
                        "substep `{}` needs a title",
                        substep.id
                    )));
                }
                if substep.kind == StepKind::Check {
                    return Err(Error::Config(format!(
                        "substep `{}` cannot be a checker; each substep gets an independent check",
                        substep.id
                    )));
                }
                for output in &substep.produces {
                    if unsafe_output_path(output) {
                        return Err(Error::Config(format!(
                            "substep `{}` has an unsafe output path `{output}`",
                            substep.id
                        )));
                    }
                }
            }
        }
        if !(1..=MAX_SUBSTEPS).contains(&count) {
            return Err(Error::Config(format!(
                "a workflow needs 1 to {MAX_SUBSTEPS} substeps"
            )));
        }

        let mut edges = HashMap::new();
        for phase in &self.phases {
            for substep in &phase.substeps {
                let mut dependencies = HashSet::new();
                for dependency in &substep.depends_on {
                    if dependency == &substep.id {
                        return Err(Error::Config(format!(
                            "substep `{}` cannot depend on itself",
                            substep.id
                        )));
                    }
                    if !substeps.contains_key(dependency.as_str()) {
                        return Err(Error::Config(format!(
                            "substep `{}` depends on unknown substep `{dependency}`",
                            substep.id
                        )));
                    }
                    if !dependencies.insert(dependency.as_str()) {
                        return Err(Error::Config(format!(
                            "substep `{}` lists dependency `{dependency}` more than once",
                            substep.id
                        )));
                    }
                }
                edges.insert(substep.id.as_str(), dependencies);
            }
        }
        let mut completed = HashSet::new();
        while completed.len() < count {
            let before = completed.len();
            for (id, dependencies) in &edges {
                if dependencies
                    .iter()
                    .all(|dependency| completed.contains(dependency))
                {
                    completed.insert(*id);
                }
            }
            if completed.len() == before {
                return Err(Error::Config(
                    "substep dependencies must not contain a cycle".to_string(),
                ));
            }
        }
        Ok(())
    }

    pub fn substeps(&self) -> impl Iterator<Item = (&PlanPhase, &PlanSubstep)> {
        self.phases
            .iter()
            .flat_map(|phase| phase.substeps.iter().map(move |substep| (phase, substep)))
    }
}

impl Workflow {
    pub fn validate(&self) -> Result<()> {
        self.proposal.validate()?;
        for (_, substep) in self.proposal.substeps() {
            if !self.cards.contains_key(&substep.id) {
                return Err(Error::Config(format!(
                    "workflow is missing an execution task for `{}`",
                    substep.id
                )));
            }
        }
        if self.cards.len() != self.proposal.substeps().count() {
            return Err(Error::Config(
                "workflow has execution tasks that are not in its proposal".to_string(),
            ));
        }
        Ok(())
    }

    pub fn ready_substeps<'a>(
        &'a self,
        completed: &HashSet<String>,
    ) -> impl Iterator<Item = &'a PlanSubstep> {
        self.proposal.substeps().filter_map(|(_, substep)| {
            (!completed.contains(&substep.id)
                && substep
                    .depends_on
                    .iter()
                    .all(|dependency| completed.contains(dependency)))
            .then_some(substep)
        })
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn unsafe_output_path(output: &str) -> bool {
    output.trim().is_empty()
        || output.starts_with(['/', '\\'])
        || output.contains(':')
        || output.split(['/', '\\']).any(|part| part == "..")
        || Path::new(output).components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
}

pub fn draft_playbook_id(card_id: &str) -> String {
    format!("draft-{card_id}")
}

pub fn is_planning_card(card: &crate::project::card::Card) -> bool {
    card.meta.playbook == draft_playbook_id(&card.meta.id)
}

fn draft_path(root: &Path, card_id: &str) -> PathBuf {
    root.join("research")
        .join(".rlab")
        .join("plans")
        .join(format!("{card_id}.json"))
}

pub fn workflow_path(root: &Path) -> PathBuf {
    root.join("research").join("workflow.json")
}

pub fn save_draft(root: &Path, card_id: &str, proposal: &PlanProposal) -> Result<()> {
    let project = Project::load(root)?;
    let card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?;
    if !is_planning_card(card) {
        return Err(Error::Config(
            "a workflow proposal can only be saved during planning".to_string(),
        ));
    }
    proposal.validate()?;
    save_json(&draft_path(root, card_id), proposal)
}

pub fn load_draft(root: &Path, card_id: &str) -> Result<Option<PlanProposal>> {
    let path = draft_path(root, card_id);
    let Some(proposal) = load_json::<PlanProposal>(&path)? else {
        return Ok(None);
    };
    proposal.validate().map_err(|err| err.in_file(&path))?;
    Ok(Some(proposal))
}

pub fn save_workflow(root: &Path, workflow: &Workflow) -> Result<()> {
    workflow.validate()?;
    save_json(&workflow_path(root), workflow)
}

pub fn load_workflow(root: &Path) -> Result<Option<Workflow>> {
    let path = workflow_path(root);
    let Some(workflow) = load_json::<Workflow>(&path)? else {
        return Ok(None);
    };
    workflow.validate().map_err(|err| err.in_file(&path))?;
    Ok(Some(workflow))
}

fn save_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path.parent().expect("workflow data path has a parent");
    std::fs::create_dir_all(parent).map_err(|source| Error::Io {
        path: parent.to_path_buf(),
        source,
    })?;
    let text =
        serde_json::to_vec_pretty(value).map_err(|source| Error::Trace { line: 0, source })?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, text).map_err(|source| Error::Io {
        path: temp.clone(),
        source,
    })?;
    if let Err(source) = std::fs::rename(&temp, path) {
        let _ = std::fs::remove_file(&temp);
        return Err(Error::Io {
            path: path.to_path_buf(),
            source,
        });
    }
    Ok(())
}

fn load_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(Error::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|source| Error::Trace { line: 0, source })
}

pub fn remove_draft(root: &Path, card_id: &str) -> Result<()> {
    let path = draft_path(root, card_id);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::Io { path, source }),
    }
}

pub fn planning_playbook(card_id: &str) -> Playbook {
    Playbook {
        id: draft_playbook_id(card_id),
        title: "Plan the task".to_string(),
        summary: "Propose a grouped workflow for the researcher to review.".to_string(),
        steps: vec![
            Step {
                id: "planning".to_string(),
                title: "Draft the workflow".to_string(),
                kind: StepKind::Work,
                summary: "Read the request and propose a validated workflow. Do not execute it."
                    .to_string(),
                produces: Vec::new(),
                tools: Vec::new(),
                ask: Vec::new(),
                gate: None,
                subagent: None,
            },
            Step {
                id: "check".to_string(),
                title: "Independent check".to_string(),
                kind: StepKind::Check,
                summary: "The checker reviews completed work after the workflow is approved."
                    .to_string(),
                produces: Vec::new(),
                tools: Vec::new(),
                ask: Vec::new(),
                gate: None,
                subagent: None,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn substep(id: &str, dependencies: &[&str]) -> PlanSubstep {
        PlanSubstep {
            id: id.into(),
            title: id.into(),
            kind: StepKind::Work,
            summary: String::new(),
            depends_on: dependencies.iter().map(|value| (*value).into()).collect(),
            produces: Vec::new(),
            tools: Vec::new(),
            ask: Vec::new(),
            gate: None,
            subagent: None,
        }
    }

    fn plan_proposal() -> PlanProposal {
        PlanProposal {
            title: "Compare two learning rates".into(),
            kind: Kind::Experiment,
            summary: "Run a controlled comparison.".into(),
            phases: vec![
                PlanPhase {
                    id: "prepare".into(),
                    title: "Prepare".into(),
                    summary: String::new(),
                    substeps: vec![substep("data", &[]), substep("config", &[])],
                },
                PlanPhase {
                    id: "evaluate".into(),
                    title: "Evaluate".into(),
                    summary: String::new(),
                    substeps: vec![substep("compare", &["data", "config"])],
                },
            ],
        }
    }

    #[test]
    fn independent_and_dependent_substeps_form_a_valid_workflow() {
        assert!(plan_proposal().validate().is_ok());
    }

    #[test]
    fn dependencies_must_reference_existing_substeps_and_be_acyclic() {
        let mut proposal = plan_proposal();
        proposal.phases[1].substeps[0].depends_on = vec!["missing".into()];
        assert!(proposal.validate().is_err());

        let mut proposal = plan_proposal();
        proposal.phases[0].substeps[0].depends_on = vec!["compare".into()];
        assert!(proposal.validate().is_err());
    }

    #[test]
    fn ready_substeps_include_independent_work_and_unlock_after_prerequisites() {
        let proposal = plan_proposal();
        let workflow = Workflow {
            id: "workflow".into(),
            prompt: String::new(),
            cards: ["data", "config", "compare"]
                .into_iter()
                .map(|id| (id.into(), format!("e0001-{id}")))
                .collect(),
            proposal,
        };
        let completed = HashSet::new();
        let ready: Vec<_> = workflow
            .ready_substeps(&completed)
            .map(|step| step.id.as_str())
            .collect();
        assert_eq!(ready, ["data", "config"]);

        let completed = ["data".into(), "config".into()].into();
        let ready: Vec<_> = workflow
            .ready_substeps(&completed)
            .map(|step| step.id.as_str())
            .collect();
        assert_eq!(ready, ["compare"]);
    }

    #[test]
    fn substeps_cannot_write_outside_the_project() {
        let mut proposal = plan_proposal();
        proposal.phases[0].substeps[0].produces = vec!["../outside.md".into()];
        assert!(proposal.validate().is_err());
    }

    #[test]
    fn planning_cards_have_a_separate_non_executable_flow() {
        let playbook = planning_playbook("f0001-task");
        assert!(playbook.problems().is_empty());
        assert_eq!(playbook.steps[0].id, "planning");
    }
}
