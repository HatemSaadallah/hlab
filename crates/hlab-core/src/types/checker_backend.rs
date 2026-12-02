//! Which program reviews a card.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CheckerBackend {
    #[default]
    Codex,
    Claude,
    Agy,
    Command,
}
