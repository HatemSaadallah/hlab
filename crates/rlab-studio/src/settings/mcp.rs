//! The Claude MCP tab: the researcher's extra MCP servers, and rlab's own session config.

use std::collections::BTreeMap;

use gpui_kit::{
    component::{button::*, input::Textarea, *},
    *,
};
use serde_json::{Value, json};

use super::SettingsPanel;
use crate::Studio;

/// The server name rlab gives its own MCP server in every session.
const RLAB_SERVER: &str = "rlab";

/// Check the servers the researcher typed: non-empty names other than rlab's, each an
/// object with a `command` or `url`.
fn validate_servers(servers: &BTreeMap<String, Value>) -> Result<(), String> {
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

impl SettingsPanel {
    pub(super) fn mcp_tab(
        &self,
        selected_card: Option<&str>,
        cx: &mut Context<Studio>,
    ) -> Stateful<Div> {
        div()
            .id("settings-mcp")
            .v_flex()
            .gap_3()
            .p_4()
            .overflow_y_scroll()
            .child(div().text_lg().child("Claude Code MCP servers"))
            .child(div().text_sm().child(
                "rlab injects its own MCP server into every Claude Code session. Add extra servers below; they are saved only in your personal settings and merged with rlab's session-specific configuration.",
            ))
            .child(div().text_sm().child(
                "Custom servers must be JSON objects with a command or URL. The name `rlab` is reserved.",
            ))
            .child(Textarea::new(&self.mcp_servers))
            .child(
                Button::new("save-mcp-settings")
                    .primary()
                    .label("Save MCP servers")
                    .on_click(cx.listener(|studio, _, _, cx| {
                        studio.settings.save_mcp_servers(cx);
                    })),
            )
            .child(div().text_sm().child("rlab's generated session configuration"))
            .child(
                div()
                    .rounded_md()
                    .p_3()
                    .bg(cx.theme().muted)
                    .child(format!("{:#}", self.session_config(selected_card))),
            )
    }

    /// The MCP config rlab gives the selected substep's session.
    fn session_config(&self, selected_card: Option<&str>) -> Value {
        let project = self
            .project_root
            .as_deref()
            .map_or_else(String::new, |path| path.display().to_string());
        let card = selected_card.unwrap_or("selected-substep");
        json!({
            "mcpServers": {
                RLAB_SERVER: {
                    "command": rlab_app::agents::live::rlab_binary().display().to_string(),
                    "args": ["mcp"],
                    "env": {
                        "RLAB_PROJECT": project,
                        "RLAB_CARD": card
                    }
                }
            }
        })
    }

    fn save_mcp_servers(&mut self, cx: &mut Context<Studio>) {
        let text = self.mcp_servers.read(cx).value();
        let parsed = serde_json::from_str::<BTreeMap<String, Value>>(&text)
            .map_err(|err| format!("Invalid MCP JSON: {err}"))
            .and_then(|servers| validate_servers(&servers).map(|()| servers));
        let servers = match parsed {
            Ok(servers) => servers,
            Err(error) => {
                self.message = Some((error, true));
                cx.notify();
                return;
            }
        };
        let previous = std::mem::replace(&mut self.personal.mcp_servers, servers);
        if let Err(err) = rlab_core::project::settings::save_prefs(&self.personal) {
            self.personal.mcp_servers = previous;
            self.message = Some((err.to_string(), true));
        } else {
            self.message = Some(("Saved personal Claude MCP settings.".into(), false));
        }
        cx.notify();
    }
}
