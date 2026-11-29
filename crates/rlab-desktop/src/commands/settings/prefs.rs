//! The researcher's personal agent settings (`~/.config/rlab/agent.json`: MCP servers,
//! billing and the API-key helper). A damaged file is reported, never read as defaults:
//! the next save would write those defaults over it and drop what it held.

use std::path::Path;

use rlab_core::project::settings::AgentPrefs;

use super::Places;
use super::files::read_optional;

/// The personal settings; defaults when the file or HOME does not exist.
pub fn read(places: &Places) -> Result<AgentPrefs, String> {
    match places.prefs.as_deref() {
        Some(path) => read_from(path),
        None => Ok(AgentPrefs::default()),
    }
}

pub fn read_from(path: &Path) -> Result<AgentPrefs, String> {
    let Some(text) = read_optional(path)? else {
        return Ok(AgentPrefs::default());
    };
    serde_json::from_str(&text).map_err(|err| {
        format!(
            "Cannot read your personal settings in {}: {err}. Fix or remove the file; Assay does not save over it.",
            path.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::testing::Fixture;

    #[test]
    fn a_missing_file_is_the_defaults() {
        let fixture = Fixture::new("");
        assert_eq!(read(&fixture.places).unwrap(), AgentPrefs::default());
    }

    #[test]
    fn a_damaged_file_is_an_error_not_the_defaults() {
        let fixture = Fixture::new("");
        let path = fixture.places.prefs.clone().unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{\"mcp_servers\": {").unwrap();
        let error = read(&fixture.places).unwrap_err();
        assert!(error.contains("agent.json"), "{error}");
    }
}
