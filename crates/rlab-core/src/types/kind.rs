//! What a card is about, and the playbook it starts with.

use std::fmt;

use serde::{Deserialize, Serialize};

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
