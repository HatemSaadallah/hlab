//! The MCP servers a Claude Code session gets: the researcher's own, from their personal
//! settings, plus Assay's server for the session's project and card.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

/// The name Assay gives its own MCP server in every session; researchers cannot use it.
pub const RLAB_SERVER: &str = "rlab";

/// The `--mcp-config` document for a session on `card_id` in `project`. Assay's server
/// replaces any custom server that tried to take its name.
pub fn session_servers(
    custom: &BTreeMap<String, Value>,
    rlab: &Path,
    project: &Path,
    card_id: &str,
) -> Value {
    let mut servers = custom.clone();
    servers.insert(
        RLAB_SERVER.to_string(),
        json!({
            "command": rlab,
            "args": ["mcp"],
            "env": { "RLAB_PROJECT": project, "RLAB_CARD": card_id }
        }),
    );
    json!({ "mcpServers": servers })
}

/// Check servers the researcher typed: non-empty names other than Assay's, each an object
/// with a string `command` or `url`.
pub fn validate_servers(servers: &BTreeMap<String, Value>) -> Result<(), String> {
    if let Some(name) = servers
        .keys()
        .find(|name| name.trim().is_empty() || *name == RLAB_SERVER)
    {
        return Err(format!("MCP server name `{name}` is empty or reserved."));
    }
    for (name, server) in servers {
        let valid =
            server.is_object() && (server["command"].is_string() || server["url"].is_string());
        if !valid {
            return Err(format!(
                "MCP server `{name}` needs an object with a string `command` or `url`."
            ));
        }
    }
    Ok(())
}

/// Parse the JSON object of servers a researcher typed and validate it.
pub fn parse_servers(text: &str) -> Result<BTreeMap<String, Value>, String> {
    let servers: BTreeMap<String, Value> =
        serde_json::from_str(text).map_err(|err| format!("Invalid MCP JSON: {err}"))?;
    validate_servers(&servers)?;
    Ok(servers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rlab_server_is_added_with_the_project_and_card() {
        let mut custom = BTreeMap::new();
        custom.insert("filesystem".to_string(), json!({ "command": "node" }));
        let config = session_servers(
            &custom,
            Path::new("/usr/bin/rlab"),
            Path::new("/p"),
            "e0001",
        );
        assert_eq!(config["mcpServers"]["filesystem"]["command"], "node");
        assert_eq!(config["mcpServers"]["rlab"]["command"], "/usr/bin/rlab");
        assert_eq!(config["mcpServers"]["rlab"]["env"]["RLAB_CARD"], "e0001");
    }

    #[test]
    fn reserved_and_empty_names_are_refused() {
        for name in ["rlab", " "] {
            let text = format!(r#"{{"{name}": {{"command": "x"}}}}"#);
            assert!(
                parse_servers(&text)
                    .unwrap_err()
                    .contains("empty or reserved")
            );
        }
    }

    #[test]
    fn a_server_needs_a_command_or_url() {
        assert!(parse_servers(r#"{"web": {"url": "http://localhost:3000"}}"#).is_ok());
        let error = parse_servers(r#"{"broken": {"args": []}}"#).unwrap_err();
        assert!(error.contains("`broken` needs an object"));
        let error = parse_servers(r#"{"broken": "node"}"#).unwrap_err();
        assert!(error.contains("`broken`"));
    }

    #[test]
    fn invalid_json_says_so() {
        assert!(
            parse_servers("{")
                .unwrap_err()
                .starts_with("Invalid MCP JSON")
        );
        assert!(
            parse_servers("[]")
                .unwrap_err()
                .starts_with("Invalid MCP JSON")
        );
    }
}
