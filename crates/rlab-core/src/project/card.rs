//! Cards: one unit of research work, stored as `research/cards/<id>.md` with YAML frontmatter.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::types::{Gate, GateState, Kind, Status};

/// A question the agent recorded for the user while no session was attached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub step: String,
    pub text: String,
    #[serde(default)]
    pub answer: Option<String>,
}

/// The YAML frontmatter of a card file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardMeta {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub playbook: String,
    pub step: String,
    pub status: Status,
    #[serde(default)]
    pub gates: BTreeMap<Gate, GateState>,
    #[serde(default)]
    pub baseline: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub links: Vec<String>,
    #[serde(default)]
    pub bound_hash: Option<String>,
    #[serde(default)]
    pub questions: Vec<Question>,
    /// GPU-hours the researcher allowed for this card's runs; `None` means no limit.
    #[serde(default)]
    pub budget_hours: Option<f64>,
}

/// A card: frontmatter plus the free-text body (acceptance criteria, notes).
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub meta: CardMeta,
    pub body: String,
}

const FENCE: &str = "---\n";

impl Card {
    pub fn parse(text: &str) -> Result<Card> {
        let rest = text.strip_prefix(FENCE).ok_or(Error::MissingFrontmatter)?;
        let end = rest.find("\n---\n").ok_or(Error::MissingFrontmatter)?;
        let yaml = &rest[..=end];
        let body = &rest[end + "\n---\n".len()..];
        let meta: CardMeta = serde_saphyr::from_str(yaml)?;
        Ok(Card {
            meta,
            body: body.to_string(),
        })
    }

    pub fn render(&self) -> Result<String> {
        let yaml = serde_saphyr::to_string(&self.meta)?;
        Ok(format!("{FENCE}{yaml}{FENCE}{}", self.body))
    }

    pub fn load(path: &Path) -> Result<Card> {
        let text = std::fs::read_to_string(path).map_err(Error::io(&path))?;
        Card::parse(&text).map_err(|err| err.in_file(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "---\nid: e0001-lr-warmup\nkind: experiment\ntitle: LR warmup\nplaybook: experiment\nstep: config\nstatus: implement\ngates:\n  G0: pass\n  G1: fail@2\n---\nWarmup helps small batches.\n";

    #[test]
    fn parses_frontmatter_and_body() {
        let card = Card::parse(SAMPLE).unwrap();
        assert_eq!(card.meta.kind, Kind::Experiment);
        assert_eq!(card.meta.gates[&Gate::G0], GateState::Pass);
        assert_eq!(card.meta.gates[&Gate::G1], GateState::Fail(2));
        assert_eq!(card.body, "Warmup helps small batches.\n");
    }

    #[test]
    fn render_round_trips() {
        let card = Card::parse(SAMPLE).unwrap();
        let again = Card::parse(&card.render().unwrap()).unwrap();
        assert_eq!(card, again);
    }

    #[test]
    fn rejects_text_without_frontmatter() {
        assert!(matches!(
            Card::parse("just text"),
            Err(Error::MissingFrontmatter)
        ));
    }
}
