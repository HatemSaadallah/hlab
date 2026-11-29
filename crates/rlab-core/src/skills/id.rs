//! A skill's id as `.rlab/rlab.toml` records it: the pack it comes from and its name,
//! e.g. `superpowers/test-driven-development`.

use std::fmt;
use std::str::FromStr;

/// The pack of the researcher's own skills in `~/.claude/skills`.
pub const PERSONAL_PACK: &str = "personal";
/// The pack of the project's own skills in `<project>/.claude/skills`.
pub const PROJECT_PACK: &str = "project";
/// The Claude Code plugin whose skills rlab picks defaults from.
pub const SUPERPOWERS_PACK: &str = "superpowers";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SkillId {
    pub pack: String,
    pub name: String,
}

impl SkillId {
    pub fn new(pack: &str, name: &str) -> SkillId {
        SkillId {
            pack: pack.to_string(),
            name: name.to_string(),
        }
    }
}

impl fmt::Display for SkillId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.pack, self.name)
    }
}

impl FromStr for SkillId {
    type Err = String;

    fn from_str(text: &str) -> Result<SkillId, String> {
        let invalid = || format!("`{text}` is not a skill id like `superpowers/brainstorming`");
        let (pack, name) = text.trim().split_once('/').ok_or_else(invalid)?;
        let valid = |part: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        if !valid(pack) || !valid(name) {
            return Err(invalid());
        }
        Ok(SkillId::new(pack, name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_names_its_pack_and_skill() {
        let id: SkillId = "superpowers/test-driven-development".parse().unwrap();
        assert_eq!(id, SkillId::new("superpowers", "test-driven-development"));
        assert_eq!(id.to_string(), "superpowers/test-driven-development");
    }

    #[test]
    fn ids_without_a_pack_or_with_paths_are_refused() {
        for text in [
            "brainstorming",
            "/brainstorming",
            "a/b/c",
            "../x/y",
            "a b/c",
        ] {
            assert!(text.parse::<SkillId>().is_err(), "{text}");
        }
    }
}
