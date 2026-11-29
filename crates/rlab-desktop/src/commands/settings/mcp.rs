//! The Claude MCP tab: the researcher's extra MCP servers, saved in their personal
//! settings, and the configuration a Claude Code session actually gets.

use std::collections::BTreeMap;

use rlab_core::agent::mcp;
use rlab_core::project::settings;
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use super::{Places, prefs};
use crate::engine::Engine;

/// The card name the preview uses when no card is selected.
const ANY_CARD: &str = "selected-substep";

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct McpView {
    /// The saved servers as pretty JSON, for the editor.
    pub text: String,
    /// What a session on the selected card gets, as pretty JSON.
    pub preview: String,
    /// The card the preview is for, if one is selected.
    pub card: Option<String>,
    /// Why saving is refused: the personal settings file could not be read.
    pub locked: Option<String>,
}

/// The result of checking what the researcher typed.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct McpCheck {
    pub problem: Option<String>,
    /// The session configuration with the typed servers, when they are valid.
    pub preview: Option<String>,
}

pub fn pretty(value: &impl Serialize) -> String {
    serde_json::to_string_pretty(value).expect("JSON values serialize")
}

/// The configuration Assay builds for a session, from the same code the sessions use.
fn preview(places: &Places, servers: &BTreeMap<String, Value>) -> String {
    let project = places.project.clone().unwrap_or_default();
    let card = places.selected_card.as_deref().unwrap_or(ANY_CARD);
    let rlab = rlab_app::agents::live::rlab_binary();
    pretty(&mcp::session_servers(servers, &rlab, &project, card))
}

pub fn mcp_view(places: &Places, problems: &mut Vec<String>) -> McpView {
    let (servers, locked) = match prefs::read(places) {
        Ok(personal) => (personal.mcp_servers, None),
        Err(error) => {
            problems.push(error.clone());
            (BTreeMap::new(), Some(error))
        }
    };
    McpView {
        text: pretty(&servers),
        preview: preview(places, &servers),
        card: places.selected_card.clone(),
        locked,
    }
}

pub fn check(places: &Places, text: &str) -> McpCheck {
    match mcp::parse_servers(text) {
        Ok(servers) => McpCheck {
            problem: None,
            preview: Some(preview(places, &servers)),
        },
        Err(problem) => McpCheck {
            problem: Some(problem),
            preview: None,
        },
    }
}

/// Replace the personal MCP servers, keeping every other personal setting.
pub fn save(places: &Places, text: &str) -> Result<String, String> {
    let servers = mcp::parse_servers(text)?;
    let path = places
        .prefs
        .as_deref()
        .ok_or("HOME is not set, so there is no personal settings folder.")?;
    let mut personal = prefs::read_from(path)?;
    personal.mcp_servers = servers;
    settings::save_prefs_to(path, &personal).map_err(|err| err.to_string())?;
    Ok("Saved your MCP servers. New Claude Code sessions will include them.".into())
}

#[tauri::command]
#[specta::specta]
pub async fn settings_check_mcp(
    engine: State<'_, Engine>,
    text: String,
) -> Result<McpCheck, String> {
    let places = super::places(&engine).await?;
    Ok(check(&places, &text))
}

#[tauri::command]
#[specta::specta]
pub async fn settings_save_mcp(engine: State<'_, Engine>, text: String) -> Result<String, String> {
    let places = super::places(&engine).await?;
    super::blocking(move || save(&places, &text)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::testing::Fixture;

    #[test]
    fn the_preview_includes_saved_servers_and_rlabs_own_for_the_card() {
        let fixture = Fixture::new("");
        let message = save(
            &fixture.places,
            r#"{"files": {"command": "node", "args": ["s.js"]}}"#,
        );
        assert!(message.unwrap().starts_with("Saved"));
        let view = mcp_view(&fixture.places, &mut Vec::new());
        assert!(view.text.contains("\"files\""));
        let preview: Value = serde_json::from_str(&view.preview).unwrap();
        assert_eq!(preview["mcpServers"]["files"]["command"], "node");
        assert_eq!(
            preview["mcpServers"]["rlab"]["env"]["RLAB_CARD"],
            "e0001-data"
        );
        let project = fixture.root().display().to_string();
        assert_eq!(
            preview["mcpServers"]["rlab"]["env"]["RLAB_PROJECT"],
            project
        );
    }

    #[test]
    fn saving_keeps_the_other_personal_settings() {
        let fixture = Fixture::new("");
        let path = fixture.places.prefs.clone().unwrap();
        let personal = settings::AgentPrefs {
            api_key_command: "pass show key".into(),
            ..settings::AgentPrefs::default()
        };
        settings::save_prefs_to(&path, &personal).unwrap();
        save(&fixture.places, "{}").unwrap();
        assert_eq!(
            settings::load_prefs_from(&path).api_key_command,
            "pass show key"
        );
    }

    #[test]
    fn a_damaged_personal_file_is_reported_and_never_saved_over() {
        let fixture = Fixture::new("");
        let path = fixture.places.prefs.clone().unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{\"api_key_command\": \"pass show key\",").unwrap();
        let mut problems = Vec::new();
        let view = mcp_view(&fixture.places, &mut problems);
        assert!(view.locked.is_some());
        assert_eq!(problems.len(), 1);
        assert!(save(&fixture.places, "{}").is_err());
        let kept = std::fs::read_to_string(&path).unwrap();
        assert_eq!(kept, "{\"api_key_command\": \"pass show key\",");
    }

    #[test]
    fn invalid_text_is_a_problem_and_saves_nothing() {
        let fixture = Fixture::new("");
        let checked = check(&fixture.places, r#"{"rlab": {"command": "x"}}"#);
        assert!(checked.problem.unwrap().contains("reserved"));
        assert_eq!(checked.preview, None);
        assert!(save(&fixture.places, "{").is_err());
        assert!(!fixture.places.prefs.unwrap().exists());
    }

    #[test]
    fn without_a_selected_card_the_preview_says_which_card() {
        let mut fixture = Fixture::new("");
        fixture.places.selected_card = None;
        let view = mcp_view(&fixture.places, &mut Vec::new());
        let preview: Value = serde_json::from_str(&view.preview).unwrap();
        assert_eq!(preview["mcpServers"]["rlab"]["env"]["RLAB_CARD"], ANY_CARD);
    }
}
