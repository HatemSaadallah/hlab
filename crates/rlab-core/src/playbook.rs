//! Playbooks: the ordered steps a card goes through, with the files each step must
//! produce, the gate that closes it, and the decisions the agent must ask the user.

use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};

/// How a step is carried out. Drives the node shape on the flow canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Deserialize)]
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
    #[serde(default)]
    pub gate: Option<String>,
    #[serde(default)]
    pub subagent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Playbook {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub steps: Vec<Step>,
}

/// Playbooks shipped inside the binary. Projects may override any of them in
/// `research/playbooks/<id>.toml`.
const BUNDLED: [(&str, &str); 8] = [
    (
        "experiment",
        include_str!("../../../assets/playbooks/experiment.toml"),
    ),
    (
        "finetune",
        include_str!("../../../assets/playbooks/finetune.toml"),
    ),
    ("eval", include_str!("../../../assets/playbooks/eval.toml")),
    ("data", include_str!("../../../assets/playbooks/data.toml")),
    (
        "sweep",
        include_str!("../../../assets/playbooks/sweep.toml"),
    ),
    (
        "reproduce",
        include_str!("../../../assets/playbooks/reproduce.toml"),
    ),
    (
        "feature",
        include_str!("../../../assets/playbooks/feature.toml"),
    ),
    ("lit", include_str!("../../../assets/playbooks/lit.toml")),
];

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
        let path = research_dir.join("playbooks").join(format!("{id}.toml"));
        match std::fs::read_to_string(&path) {
            Ok(text) => Playbook::parse(&text).map_err(|err| err.in_file(&path)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Playbook::bundled(id),
            Err(source) => Err(Error::Io { path, source }),
        }
    }

    pub fn step_index(&self, step_id: &str) -> Option<usize> {
        self.steps.iter().position(|step| step.id == step_id)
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
    fn unknown_playbook_is_an_error() {
        assert!(matches!(
            Playbook::bundled("nope"),
            Err(Error::UnknownPlaybook(_))
        ));
    }
}
