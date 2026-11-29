//! A proposed workflow: major steps that group substeps, and the dependency graph
//! between substeps. The planner writes it; Assay validates it before the researcher
//! sees it, and again before it is approved.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::types::{Gate, Kind, StepKind};

pub const MAX_MAJOR_STEPS: usize = 12;
pub const MAX_SUBSTEPS: usize = 24;
const MAX_TITLE: usize = 120;

/// Records Assay keeps for itself. A substep may never be asked to produce them, or the
/// gate that checks its outputs would push the agent to forge them.
const RESERVED_OUTPUTS: [&str; 8] = [
    ".rlab",
    "research/traces",
    "research/checks",
    "research/cards",
    "research/workflow.json",
    "research/generated",
    "research/.rlab",
    ".git",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub title: String,
    pub kind: Kind,
    #[serde(default)]
    pub summary: String,
    /// Serialised as `phases` so existing drafts and the MCP schema stay valid.
    #[serde(rename = "phases")]
    pub major_steps: Vec<MajorStep>,
}

/// A grouping of substeps. Major steps do not imply an order; only `depends_on` does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MajorStep {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub substeps: Vec<Substep>,
}

/// One actionable piece of work, executed and checked on its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Substep {
    pub id: String,
    pub title: String,
    pub kind: StepKind,
    #[serde(default)]
    pub summary: String,
    /// Substeps that must pass their checks first. Required: an empty list is a decision
    /// ("independent"), never the result of a missing or misspelt field.
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub produces: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub ask: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<Gate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent: Option<String>,
    /// The planner's estimate of the agent's working time, in minutes, runs included.
    /// It feeds the workflow's ETA until the agent reports its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_minutes: Option<u32>,
}

impl Proposal {
    pub fn substeps(&self) -> impl Iterator<Item = (&MajorStep, &Substep)> {
        self.major_steps
            .iter()
            .flat_map(|major| major.substeps.iter().map(move |substep| (major, substep)))
    }

    pub fn substep(&self, id: &str) -> Option<&Substep> {
        self.substeps()
            .map(|(_, substep)| substep)
            .find(|substep| substep.id == id)
    }

    /// Every rule a proposal must satisfy before the researcher can approve it.
    pub fn validate(&self) -> Result<()> {
        self.validate_header()?;
        let substeps = self.validate_major_steps()?;
        validate_dependencies(&substeps)?;
        if let Some(cycle) = find_cycle(&substeps) {
            return Err(invalid(format!(
                "substep dependencies form a cycle: {}",
                cycle.join(" → ")
            )));
        }
        Ok(())
    }

    fn validate_header(&self) -> Result<()> {
        if self.title.trim().is_empty() {
            return Err(invalid("a workflow needs a title"));
        }
        if self.title.chars().count() > MAX_TITLE {
            return Err(invalid(format!(
                "the workflow title must be {MAX_TITLE} characters or fewer"
            )));
        }
        if !(1..=MAX_MAJOR_STEPS).contains(&self.major_steps.len()) {
            return Err(invalid(format!(
                "a workflow needs 1 to {MAX_MAJOR_STEPS} major steps"
            )));
        }
        Ok(())
    }

    /// Check major steps and substeps one by one; returns every substep by id.
    fn validate_major_steps(&self) -> Result<HashMap<&str, &Substep>> {
        let mut major_ids = HashSet::new();
        let mut substeps = HashMap::new();
        for major in &self.major_steps {
            check_id("major step", &major.id)?;
            if !major_ids.insert(major.id.as_str()) {
                return Err(invalid(format!(
                    "major step id `{}` is used twice",
                    major.id
                )));
            }
            if major.title.trim().is_empty() {
                return Err(invalid(format!("major step `{}` needs a title", major.id)));
            }
            if major.substeps.is_empty() {
                return Err(invalid(format!(
                    "major step `{}` needs at least one substep",
                    major.id
                )));
            }
            for substep in &major.substeps {
                validate_substep(substep)?;
                if substeps.insert(substep.id.as_str(), substep).is_some() {
                    return Err(invalid(format!(
                        "substep id `{}` is used twice",
                        substep.id
                    )));
                }
            }
        }
        if substeps.len() > MAX_SUBSTEPS {
            return Err(invalid(format!(
                "a workflow can have at most {MAX_SUBSTEPS} substeps"
            )));
        }
        Ok(substeps)
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Config(message.into())
}

/// Ids are lowercase letters, digits, `-` and `_`, as the planning prompt asks.
fn check_id(what: &str, id: &str) -> Result<()> {
    let valid = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if valid {
        Ok(())
    } else {
        Err(invalid(format!(
            "{what} id `{id}` must use only lowercase letters, digits, - or _"
        )))
    }
}

fn validate_substep(substep: &Substep) -> Result<()> {
    check_id("substep", &substep.id)?;
    if substep.title.trim().is_empty() {
        return Err(invalid(format!("substep `{}` needs a title", substep.id)));
    }
    if substep.kind == StepKind::Check {
        return Err(invalid(format!(
            "substep `{}` cannot be a checker step; Assay checks every substep independently",
            substep.id
        )));
    }
    if let Some(gate) = substep.gate
        && !Gate::PLANNABLE.contains(&gate)
    {
        return Err(invalid(format!(
            "substep `{}` uses gate {gate}; a substep can only close with G2 or G3",
            substep.id
        )));
    }
    if substep.gate == Some(Gate::G2) && substep.kind != StepKind::Run {
        return Err(invalid(format!(
            "substep `{}` uses gate G2, which only applies to run substeps",
            substep.id
        )));
    }
    if let Some(name) = &substep.subagent
        && crate::agent::subagents::definitions().get(name).is_none()
    {
        return Err(invalid(format!(
            "substep `{}` names unknown subagent `{name}`",
            substep.id
        )));
    }
    let mut outputs = HashSet::new();
    for output in &substep.produces {
        if let Some(problem) = output_problem(output) {
            return Err(invalid(format!(
                "substep `{}` output `{output}` {problem}",
                substep.id
            )));
        }
        if !outputs.insert(output.as_str()) {
            return Err(invalid(format!(
                "substep `{}` lists output `{output}` twice",
                substep.id
            )));
        }
    }
    Ok(())
}

/// Why an output path is not allowed, if it is not.
fn output_problem(output: &str) -> Option<&'static str> {
    let path = Path::new(output);
    let escapes = output.trim().is_empty()
        || output.starts_with(['/', '\\'])
        || output.contains(':')
        || path.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        });
    if escapes {
        return Some("must be a relative path inside the project");
    }
    let normalised = output.trim_start_matches("./");
    let reserved = RESERVED_OUTPUTS
        .iter()
        .any(|record| normalised == *record || normalised.starts_with(&format!("{record}/")));
    reserved.then_some("is one of Assay's own records")
}

fn validate_dependencies(substeps: &HashMap<&str, &Substep>) -> Result<()> {
    for substep in substeps.values() {
        let mut seen = HashSet::new();
        for dependency in &substep.depends_on {
            if dependency == &substep.id {
                return Err(invalid(format!(
                    "substep `{}` cannot depend on itself",
                    substep.id
                )));
            }
            if !substeps.contains_key(dependency.as_str()) {
                return Err(invalid(format!(
                    "substep `{}` depends on unknown substep `{dependency}`",
                    substep.id
                )));
            }
            if !seen.insert(dependency.as_str()) {
                return Err(invalid(format!(
                    "substep `{}` lists `{dependency}` twice",
                    substep.id
                )));
            }
        }
    }
    Ok(())
}

/// A dependency cycle, as the ids around it with the first repeated at the end.
fn find_cycle(substeps: &HashMap<&str, &Substep>) -> Option<Vec<String>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Visiting,
        Done,
    }
    fn visit<'a>(
        id: &'a str,
        substeps: &HashMap<&'a str, &'a Substep>,
        marks: &mut HashMap<&'a str, Mark>,
        path: &mut Vec<&'a str>,
    ) -> Option<Vec<String>> {
        match marks.get(id) {
            Some(Mark::Done) => return None,
            Some(Mark::Visiting) => {
                let start = path.iter().position(|step| *step == id).unwrap_or(0);
                let mut cycle: Vec<String> =
                    path[start..].iter().map(|step| step.to_string()).collect();
                cycle.push(id.to_string());
                return Some(cycle);
            }
            None => {}
        }
        marks.insert(id, Mark::Visiting);
        path.push(id);
        for dependency in &substeps[id].depends_on {
            if let Some(cycle) = visit(dependency, substeps, marks, path) {
                return Some(cycle);
            }
        }
        path.pop();
        marks.insert(id, Mark::Done);
        None
    }
    let mut marks = HashMap::new();
    let mut ids: Vec<&str> = substeps.keys().copied().collect();
    ids.sort_unstable();
    ids.into_iter()
        .find_map(|id| visit(id, substeps, &mut marks, &mut Vec::new()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn substep(id: &str, depends_on: &[&str]) -> Substep {
        Substep {
            id: id.to_string(),
            title: format!("Do {id}"),
            kind: StepKind::Work,
            summary: String::new(),
            depends_on: depends_on.iter().map(|dep| dep.to_string()).collect(),
            produces: Vec::new(),
            tools: Vec::new(),
            ask: Vec::new(),
            gate: None,
            subagent: None,
            estimate_minutes: None,
        }
    }

    pub(crate) fn proposal(substeps: Vec<Substep>) -> Proposal {
        Proposal {
            title: "Compare learning rates".to_string(),
            kind: Kind::Experiment,
            summary: String::new(),
            major_steps: vec![MajorStep {
                id: "main".to_string(),
                title: "Main".to_string(),
                summary: String::new(),
                substeps,
            }],
        }
    }

    fn error_of(proposal: &Proposal) -> String {
        proposal.validate().unwrap_err().to_string()
    }

    #[test]
    fn independent_and_dependent_substeps_are_valid() {
        let plan = proposal(vec![
            substep("data", &[]),
            substep("train", &["data"]),
            substep("eval", &["train", "data"]),
        ]);
        assert!(plan.validate().is_ok());
    }

    #[test]
    fn cycle_error_names_the_cycle() {
        let plan = proposal(vec![
            substep("a", &["c"]),
            substep("b", &["a"]),
            substep("c", &["b"]),
        ]);
        assert!(
            error_of(&plan).contains("a → c → b → a"),
            "{}",
            error_of(&plan)
        );
    }

    #[test]
    fn self_dependency_is_rejected() {
        assert!(
            error_of(&proposal(vec![substep("a", &["a"])])).contains("cannot depend on itself")
        );
    }

    #[test]
    fn unknown_dependency_is_rejected() {
        assert!(
            error_of(&proposal(vec![substep("a", &["ghost"])])).contains("unknown substep `ghost`")
        );
    }

    #[test]
    fn substep_ids_must_be_unique_across_major_steps() {
        let mut plan = proposal(vec![substep("a", &[])]);
        plan.major_steps.push(MajorStep {
            id: "second".to_string(),
            title: "Second".to_string(),
            summary: String::new(),
            substeps: vec![substep("a", &[])],
        });
        assert!(error_of(&plan).contains("`a` is used twice"));
    }

    #[test]
    fn uppercase_ids_are_rejected() {
        assert!(error_of(&proposal(vec![substep("Train", &[])])).contains("lowercase"));
    }

    #[test]
    fn outputs_outside_the_project_are_rejected() {
        for path in ["/etc/passwd", "../x.md", "C:/x.md", "a/../../b"] {
            let mut step = substep("a", &[]);
            step.produces = vec![path.to_string()];
            assert!(
                error_of(&proposal(vec![step])).contains("inside the project"),
                "{path}"
            );
        }
    }

    #[test]
    fn outputs_may_not_name_rlab_records() {
        for path in [
            "research/traces/x.jsonl",
            "research/workflow.json",
            ".git/config",
            "./research/checks/a.md",
        ] {
            let mut step = substep("a", &[]);
            step.produces = vec![path.to_string()];
            assert!(
                error_of(&proposal(vec![step])).contains("Assay's own records"),
                "{path}"
            );
        }
    }

    #[test]
    fn run_gate_needs_a_run_substep() {
        let mut step = substep("a", &[]);
        step.gate = Some(Gate::G2);
        assert!(error_of(&proposal(vec![step])).contains("only applies to run"));
    }

    #[test]
    fn missing_depends_on_fails_to_parse() {
        let json = r#"{"title":"T","kind":"experiment","phases":[{"id":"m","title":"M","substeps":[{"id":"a","title":"A","kind":"work"}]}]}"#;
        assert!(serde_json::from_str::<Proposal>(json).is_err());
    }

    #[test]
    fn misspelt_fields_fail_to_parse() {
        let json = r#"{"title":"T","kind":"experiment","phases":[{"id":"m","title":"M","substeps":[{"id":"a","title":"A","kind":"work","depends_on":[],"dependencies":["b"]}]}]}"#;
        assert!(serde_json::from_str::<Proposal>(json).is_err());
    }

    #[test]
    fn checker_gate_is_not_plannable() {
        let mut step = substep("a", &[]);
        step.gate = Some(Gate::G4);
        assert!(error_of(&proposal(vec![step])).contains("only close with G2 or G3"));
    }

    #[test]
    fn unknown_gate_fails_to_parse() {
        let json = r#"{"title":"T","kind":"experiment","phases":[{"id":"m","title":"M","substeps":[{"id":"a","title":"A","kind":"work","depends_on":[],"gate":"G9"}]}]}"#;
        assert!(serde_json::from_str::<Proposal>(json).is_err());
    }
}
