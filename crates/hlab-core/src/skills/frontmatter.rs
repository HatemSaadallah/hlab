//! The `name` and `description` a `SKILL.md` declares in its YAML front matter.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillHeader {
    pub name: String,
    pub description: String,
}

#[derive(Deserialize)]
struct Raw {
    name: Option<String>,
    description: Option<String>,
}

/// Read the front matter of a `SKILL.md`. A skill without a `name` is named after its
/// folder, as the agents do.
pub fn parse(text: &str, folder: &str) -> Result<SkillHeader, String> {
    let body = text.trim_start_matches('\u{feff}');
    let rest = body
        .strip_prefix("---")
        .ok_or("it does not start with `---` front matter")?;
    let end = rest
        .find("\n---")
        .ok_or("its front matter has no closing `---`")?;
    let raw: Raw = serde_saphyr::from_str(&rest[..end]).map_err(|err| err.to_string())?;
    let name = raw
        .name
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| folder.to_string());
    let description = raw
        .description
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    Ok(SkillHeader { name, description })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_and_description_are_read_from_quoted_yaml() {
        let text = "---\nname: brainstorming\ndescription: \"You MUST use this: before work\"\n---\n# Body\n";
        let header = parse(text, "brainstorming").unwrap();
        assert_eq!(header.name, "brainstorming");
        assert_eq!(header.description, "You MUST use this: before work");
    }

    #[test]
    fn a_folded_description_becomes_one_line_and_a_missing_name_uses_the_folder() {
        let text = "---\ndescription: >\n  Coding rules\n  for this project.\nlicense: MIT\n---\n";
        let header = parse(text, "project-rules").unwrap();
        assert_eq!(header.name, "project-rules");
        assert_eq!(header.description, "Coding rules for this project.");
    }

    #[test]
    fn a_file_without_front_matter_is_refused() {
        assert!(parse("# Just a heading\n", "notes").is_err());
        assert!(parse("---\nname: x\n", "x").is_err());
    }
}
