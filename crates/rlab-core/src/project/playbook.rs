//! Playbooks: the ordered steps a card goes through, with the files each step must
//! produce, the gate that closes it, and the decisions the agent must ask the user.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// How a step is carried out. Drives the node shape on the flow canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepKind {
    /// The agent writes code, configs or notes.
    Work,
    /// The user has to decide something before the card can go on.
    Ask,
    /// A training or evaluation run, started detached through `rlab run`.
    Run,
    /// A mechanical gate checked by rlab itself.
    Gate,
    /// The independent checker agent reviews the card.
    Check,
}

impl StepKind {
    /// Kinds a planner may give a substep; the check is always added by rlab.
    pub const PLANNABLE: [StepKind; 4] =
        [StepKind::Work, StepKind::Ask, StepKind::Run, StepKind::Gate];

    pub fn name(self) -> &'static str {
        match self {
            StepKind::Work => "work",
            StepKind::Ask => "ask",
            StepKind::Run => "run",
            StepKind::Gate => "gate",
            StepKind::Check => "check",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub title: String,
    pub kind: StepKind,
    #[serde(default)]
    pub summary: String,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playbook {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub steps: Vec<Step>,
}

/// Playbooks shipped inside the binary. Projects may override any of them in
/// `research/playbooks/<id>.toml`.
const BUNDLED: [(&str, &str); 9] = [
    (
        "experiment",
        include_str!("../../../../assets/playbooks/experiment.toml"),
    ),
    (
        "finetune",
        include_str!("../../../../assets/playbooks/finetune.toml"),
    ),
    (
        "eval",
        include_str!("../../../../assets/playbooks/eval.toml"),
    ),
    (
        "data",
        include_str!("../../../../assets/playbooks/data.toml"),
    ),
    (
        "sweep",
        include_str!("../../../../assets/playbooks/sweep.toml"),
    ),
    (
        "reproduce",
        include_str!("../../../../assets/playbooks/reproduce.toml"),
    ),
    (
        "feature",
        include_str!("../../../../assets/playbooks/feature.toml"),
    ),
    ("lit", include_str!("../../../../assets/playbooks/lit.toml")),
    (
        "deck",
        include_str!("../../../../assets/playbooks/deck.toml"),
    ),
];

/// Ids of every bundled playbook.
pub fn bundled_ids() -> Vec<&'static str> {
    BUNDLED.iter().map(|(id, _)| *id).collect()
}

pub fn generated_path(research_dir: &Path, id: &str) -> std::path::PathBuf {
    research_dir.join("generated").join(format!("{id}.toml"))
}

fn override_path(research_dir: &Path, id: &str) -> std::path::PathBuf {
    research_dir.join("playbooks").join(format!("{id}.toml"))
}

impl Playbook {
    pub fn parse(text: &str) -> Result<Playbook> {
        Ok(toml::from_str(text)?)
    }

    pub fn bundled(id: &str) -> Result<Playbook> {
        let (_, text) = BUNDLED
            .iter()
            .find(|(name, _)| *name == id)
            .ok_or_else(|| Error::UnknownPlaybook(id.to_string()))?;
        Playbook::parse(text)
    }

    /// The project's override if it has one, otherwise the bundled playbook.
    pub fn for_project(research_dir: &Path, id: &str) -> Result<Playbook> {
        for path in [
            override_path(research_dir, id),
            generated_path(research_dir, id),
        ] {
            match std::fs::read_to_string(&path) {
                Ok(text) => return Playbook::parse(&text).map_err(|err| err.in_file(&path)),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => return Err(Error::Io { path, source }),
            }
        }
        Playbook::bundled(id)
    }

    /// Save a playbook rlab generated (for a planner or a workflow substep). Generated
    /// playbooks live apart from the researcher's own overrides, and are committed.
    pub fn save_generated(&self, research_dir: &Path) -> Result<()> {
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(Error::Config(problems.join("; ")));
        }
        let text = toml::to_string_pretty(self).map_err(|err| Error::Config(err.to_string()))?;
        crate::fsutil::write_atomic(&generated_path(research_dir, &self.id), text.as_bytes())
    }

    pub fn remove_generated(research_dir: &Path, id: &str) -> Result<()> {
        crate::fsutil::remove_if_present(&generated_path(research_dir, id))
    }

    pub fn step_index(&self, step_id: &str) -> Option<usize> {
        self.steps.iter().position(|step| step.id == step_id)
    }

    /// Problems that would break cards using this playbook. Empty means it is valid.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.steps.is_empty() {
            problems.push("a playbook needs at least one step".to_string());
        }
        let mut seen = std::collections::HashSet::new();
        for step in &self.steps {
            let valid_id = !step.id.is_empty()
                && step
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !valid_id {
                problems.push(format!(
                    "step id `{}` must be letters, digits, - or _",
                    step.id
                ));
            }
            if !seen.insert(step.id.as_str()) {
                problems.push(format!("step id `{}` is used twice", step.id));
            }
            if step.title.trim().is_empty() {
                problems.push(format!("step `{}` needs a title", step.id));
            }
        }
        if self
            .steps
            .last()
            .is_some_and(|step| step.kind != StepKind::Check)
        {
            problems.push("the last step must be the checker's (kind = check)".to_string());
        }
        problems
    }

    /// Save as the project's override of this playbook, after validating it.
    pub fn save_override(&self, research_dir: &Path) -> Result<()> {
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(Error::Config(problems.join("; ")));
        }
        let path = override_path(research_dir, &self.id);
        let text = toml::to_string_pretty(self).map_err(|err| Error::Config(err.to_string()))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        std::fs::write(&path, text).map_err(|source| Error::Io { path, source })
    }

    /// Go back to the bundled playbook by removing the project's override.
    pub fn reset_override(research_dir: &Path, id: &str) -> Result<()> {
        let path = override_path(research_dir, id);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(Error::Io { path, source }),
        }
    }

    pub fn has_override(research_dir: &Path, id: &str) -> bool {
        override_path(research_dir, id).exists()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_playbook_parses_with_unique_step_ids() {
        for (id, _) in BUNDLED {
            let playbook = Playbook::bundled(id).unwrap();
            assert_eq!(playbook.id, id);
            let mut ids: Vec<&str> = playbook.steps.iter().map(|s| s.id.as_str()).collect();
            let count = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), count, "duplicate step id in {id}");
        }
    }

    #[test]
    fn every_bundled_playbook_ends_with_the_checker() {
        for (id, _) in BUNDLED {
            let playbook = Playbook::bundled(id).unwrap();
            let last = playbook.steps.last().unwrap();
            assert_eq!(
                last.kind,
                StepKind::Check,
                "{id} must end with a check step"
            );
        }
    }

    #[test]
    fn edited_playbook_round_trips_through_its_override() {
        let dir = tempfile::tempdir().unwrap();
        let mut playbook = Playbook::bundled("feature").unwrap();
        playbook.steps[0].title = "Write the acceptance criteria".to_string();
        playbook.save_override(dir.path()).unwrap();
        assert_eq!(
            Playbook::for_project(dir.path(), "feature").unwrap(),
            playbook
        );
        Playbook::reset_override(dir.path(), "feature").unwrap();
        assert_eq!(
            Playbook::for_project(dir.path(), "feature").unwrap(),
            Playbook::bundled("feature").unwrap()
        );
    }

    #[test]
    fn playbook_without_a_final_checker_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut playbook = Playbook::bundled("feature").unwrap();
        playbook.steps.pop();
        assert!(playbook.save_override(dir.path()).is_err());
    }

    #[test]
    fn unknown_playbook_is_an_error() {
        assert!(matches!(
            Playbook::bundled("nope"),
            Err(Error::UnknownPlaybook(_))
        ));
    }
}
