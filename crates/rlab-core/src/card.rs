//! Cards: one unit of research work, stored as `research/cards/<id>.md` with YAML frontmatter.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// What a card is about. Each kind has a default playbook of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Experiment,
    Finetune,
    Eval,
    Data,
    Sweep,
    Reproduce,
    Feature,
    Lit,
    Deck,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Experiment,
        Kind::Finetune,
        Kind::Eval,
        Kind::Data,
        Kind::Sweep,
        Kind::Reproduce,
        Kind::Feature,
        Kind::Lit,
        Kind::Deck,
    ];

    /// One-letter prefix used in card ids, e.g. `e0007-lr-warmup`.
    pub fn id_prefix(self) -> char {
        match self {
            Kind::Experiment => 'e',
            Kind::Finetune => 't',
            Kind::Eval => 'v',
            Kind::Data => 'd',
            Kind::Sweep => 's',
            Kind::Reproduce => 'r',
            Kind::Feature => 'f',
            Kind::Lit => 'p',
            Kind::Deck => 'k',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Experiment => "experiment",
            Kind::Finetune => "finetune",
            Kind::Eval => "eval",
            Kind::Data => "data",
            Kind::Sweep => "sweep",
            Kind::Reproduce => "reproduce",
            Kind::Feature => "feature",
            Kind::Lit => "lit",
            Kind::Deck => "deck",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Board column. Only the checker moves a card from `Check` to `Done`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Plan,
    Implement,
    Check,
    Done,
    Stale,
    Blocked,
    NeedsYou,
    Abandoned,
}

impl Status {
    /// Columns shown on the board, in order.
    pub const COLUMNS: [Status; 5] = [
        Status::Plan,
        Status::Implement,
        Status::Check,
        Status::Done,
        Status::Stale,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Status::Plan => "plan",
            Status::Implement => "implement",
            Status::Check => "check",
            Status::Done => "done",
            Status::Stale => "stale",
            Status::Blocked => "blocked",
            Status::NeedsYou => "needs-you",
            Status::Abandoned => "abandoned",
        }
    }
}

/// Result of one gate, written as `pending`, `pass` or `fail@<n>` where `n` is the
/// attempt or verdict number that failed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum GateState {
    Pending,
    Pass,
    Fail(u32),
}

impl TryFrom<String> for GateState {
    type Error = String;

    fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
        match text.as_str() {
            "pending" => Ok(GateState::Pending),
            "pass" => Ok(GateState::Pass),
            other => other
                .strip_prefix("fail@")
                .and_then(|number| number.parse().ok())
                .map(GateState::Fail)
                .ok_or_else(|| {
                    format!("gate state must be pending, pass or fail@<n>, got `{other}`")
                }),
        }
    }
}

impl From<GateState> for String {
    fn from(state: GateState) -> String {
        match state {
            GateState::Pending => "pending".to_string(),
            GateState::Pass => "pass".to_string(),
            GateState::Fail(number) => format!("fail@{number}"),
        }
    }
}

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
    pub gates: BTreeMap<String, GateState>,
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
        let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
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
        assert_eq!(card.meta.gates["G0"], GateState::Pass);
        assert_eq!(card.meta.gates["G1"], GateState::Fail(2));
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
