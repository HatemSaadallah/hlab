//! Which Claude model an agent session uses.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A Claude Code model alias, or a full model id. Stored as the string Claude Code
/// takes (`default` lets Claude Code choose).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Model {
    #[default]
    Default,
    Fable,
    Opus,
    Sonnet,
    Haiku,
    /// A full model id, such as `claude-opus-5-5`.
    Id(String),
}

impl Model {
    /// The choices offered in pickers; any other model is typed as an id.
    pub const CHOICES: [Model; 5] = [
        Model::Default,
        Model::Fable,
        Model::Opus,
        Model::Sonnet,
        Model::Haiku,
    ];

    pub fn parse(text: &str) -> Model {
        match text.trim() {
            "" | "default" => Model::Default,
            "fable" => Model::Fable,
            "opus" => Model::Opus,
            "sonnet" => Model::Sonnet,
            "haiku" => Model::Haiku,
            id => Model::Id(id.to_string()),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Model::Default => "default",
            Model::Fable => "fable",
            Model::Opus => "opus",
            Model::Sonnet => "sonnet",
            Model::Haiku => "haiku",
            Model::Id(id) => id,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Model::Default => "Default",
            Model::Fable => "Fable",
            Model::Opus => "Opus",
            Model::Sonnet => "Sonnet",
            Model::Haiku => "Haiku",
            Model::Id(id) => id,
        }
    }

    /// The value for `claude --model`, or `None` to let Claude Code choose.
    pub fn flag(&self) -> Option<&str> {
        (*self != Model::Default).then(|| self.as_str())
    }
}

impl From<String> for Model {
    fn from(text: String) -> Model {
        Model::parse(&text)
    }
}

impl From<Model> for String {
    fn from(model: Model) -> String {
        model.as_str().to_string()
    }
}

impl fmt::Display for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_and_ids_round_trip_through_their_string() {
        for text in ["default", "fable", "opus", "claude-opus-5-5"] {
            assert_eq!(String::from(Model::parse(text)), text);
        }
    }

    #[test]
    fn default_passes_no_flag() {
        assert_eq!(Model::Default.flag(), None);
        assert_eq!(Model::Opus.flag(), Some("opus"));
    }
}
