//! `rlab mcp`: a minimal MCP server on stdio that gives the agent an `ask_user` tool.
//!
//! The tool does no I/O of its own. Claude Code asks the studio for permission before
//! every call; the studio shows the question, and puts the researcher's answer into the
//! tool input (`answer`) when it allows the call. The tool then hands that answer back.
//! Every question and answer therefore passes through the studio, which records it in
//! the card's trace. Under Codex the studio tools are Codex `dynamicTools` instead;
//! under AGY, whose permission replies cannot carry an answer, the call goes to the
//! studio through the AGY driver's bridge socket (see [`StudioRoute`]).

use std::io::{BufRead, Write};
use std::path::PathBuf;

use rlab_core::agent::agy::bridge::{self, BridgeReply, STUDIO_SOCKET_ENV};

use rlab_core::types::AgentBackend;
use serde_json::{Value, json};

pub use rlab_core::agent::tools::ASK_TOOL;

mod eta;
mod revision;
mod tools;
pub use eta::{ETA_TOOL, eta_tool_definition};
pub use revision::{SUBMIT_REVISION_TOOL, submit_revision_tool_definition};
pub use tools::*;
/// Which project and card this server acts on, given by the studio in the environment.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub project: Option<PathBuf>,
    pub card: Option<String>,
    /// The agent that started this server; `None` is Claude Code.
    pub host: Option<AgentBackend>,
    /// The AGY driver's studio bridge, when the host is AGY.
    pub studio_socket: Option<PathBuf>,
}

/// How the studio-handled tools (`ask_user` and the lead's substep tools) reach the studio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioRoute {
    /// Claude Code asks the studio for permission, and the studio fills in the answer.
    Permission,
    /// Codex's own `dynamicTools` carry them, so this server leaves them out.
    HostTools,
    /// AGY: the call goes to the studio through the driver's bridge socket.
    Bridge(PathBuf),
    /// AGY without a bridge: there is no way to the studio, so they are left out.
    Unavailable,
}

impl Context {
    pub fn from_env() -> Context {
        Context {
            project: std::env::var_os("RLAB_PROJECT").map(PathBuf::from),
            card: std::env::var("RLAB_CARD").ok(),
            host: parse_host(std::env::var("RLAB_HOST").ok()),
            studio_socket: std::env::var_os(STUDIO_SOCKET_ENV).map(PathBuf::from),
        }
    }

    pub fn studio_route(&self) -> StudioRoute {
        match (self.host, &self.studio_socket) {
            (None | Some(AgentBackend::Claude), _) => StudioRoute::Permission,
            (Some(AgentBackend::Codex), _) => StudioRoute::HostTools,
            (Some(AgentBackend::Agy), Some(socket)) => StudioRoute::Bridge(socket.clone()),
            (Some(AgentBackend::Agy), None) => StudioRoute::Unavailable,
        }
    }
}

/// Read `RLAB_HOST`. An unknown value is reported on stderr (the MCP log) and treated
/// as Claude Code, the host that needs no variable.
fn parse_host(value: Option<String>) -> Option<AgentBackend> {
    let value = value?;
    let host = AgentBackend::ALL
        .into_iter()
        .find(|backend| backend.as_str() == value);
    if host.is_none() {
        eprintln!("rlab mcp: unknown RLAB_HOST `{value}`; serving as for Claude Code");
    }
    host
}

/// Serve JSON-RPC requests from stdin until it closes.
pub fn serve(context: &Context) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(request) => handle(context, &request),
            Err(err) => Some(error_reply(
                Value::Null,
                -32700,
                &format!("parse error: {err}"),
            )),
        };
        if let Some(reply) = reply {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// The reply to one JSON-RPC message, or `None` for notifications.
pub fn handle(context: &Context, request: &Value) -> Option<Value> {
    let id = request.get("id")?.clone();
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => initialize(&params),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tool_definitions(context) }),
        "tools/call" => call_tool(context, &params),
        _ => return Some(error_reply(id, -32601, &format!("unknown method {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn tool_definitions(context: &Context) -> Vec<Value> {
    let is_lead = crate::mcp_lead::is_lead(context);
    let (ask, lead_studio_tools) = studio_tool_definitions(&context.studio_route(), is_lead);
    let mut tools: Vec<Value> = ask.into_iter().collect();
    tools.extend([
        complete_tool_definition(),
        blocked_tool_definition(),
        propose_tool_definition(),
        submit_revision_tool_definition(),
        decision_tool_definition(),
        eta_tool_definition(),
    ]);
    if is_lead {
        tools.extend(crate::mcp_lead::definitions(lead_studio_tools));
    }
    tools
}

/// `ask_user` and the lead's studio tools as this host should see them. Through the
/// bridge they come back as the tool result, so they have no studio-filled fields.
fn studio_tool_definitions(route: &StudioRoute, is_lead: bool) -> (Option<Value>, Vec<Value>) {
    match route {
        StudioRoute::Permission => (
            Some(ask_tool_definition()),
            rlab_core::agent::tools::studio_lead_tool_definitions(),
        ),
        StudioRoute::Bridge(_) => {
            let mut tools = rlab_core::agent::tools::codex_dynamic_tools(is_lead);
            for tool in &mut tools {
                if let Some(fields) = tool.as_object_mut() {
                    fields.remove("type");
                }
            }
            let ask = tools.iter().position(|tool| tool["name"] == ASK_TOOL);
            (ask.map(|at| tools.remove(at)), tools)
        }
        StudioRoute::HostTools | StudioRoute::Unavailable => (None, Vec::new()),
    }
}

fn initialize(params: &Value) -> Value {
    let version = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or("2025-06-18");
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "rlab", "version": env!("CARGO_PKG_VERSION") },
    })
}

fn call_tool(context: &Context, params: &Value) -> Value {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if is_studio_tool(name)
        && let StudioRoute::Bridge(socket) = context.studio_route()
    {
        return through_bridge(context, &socket, name, params);
    }
    run_tool(context, name, params)
}

fn is_studio_tool(name: &str) -> bool {
    use crate::mcp_lead::{MESSAGE_TOOL, START_TOOL, STOP_TOOL};
    [ASK_TOOL, MESSAGE_TOOL, START_TOOL, STOP_TOOL].contains(&name)
}

/// Hand a studio tool call to the studio and wait; once it answers, the tool runs on
/// the input the studio filled in, exactly as it does under Claude Code.
fn through_bridge(
    context: &Context,
    socket: &std::path::Path,
    name: &str,
    params: &Value,
) -> Value {
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    match bridge::ask_studio(socket, name, &arguments) {
        Ok(BridgeReply::Allowed { input }) => {
            let answered = json!({ "name": name, "arguments": input });
            run_tool(context, name, &answered)
        }
        Ok(BridgeReply::Denied { message }) => tool_text(&message, true),
        Err(err) => tool_text(&format!("Assay could not reach the studio: {err}"), true),
    }
}

fn run_tool(context: &Context, name: &str, params: &Value) -> Value {
    match name {
        ASK_TOOL => ask(params),
        COMPLETE_TOOL => complete(context, params),
        BLOCKED_TOOL => blocked(context, params),
        DECISION_TOOL => record_decision(context, params),
        PROPOSE_TOOL => propose(context, params),
        SUBMIT_REVISION_TOOL => revision::submit_revision(context, params),
        ETA_TOOL => eta::update_eta(context, params),
        other => crate::mcp_lead::call(context, other, params)
            .unwrap_or_else(|| tool_text(&format!("unknown tool {other}"), true)),
    }
}

pub fn tool_text(text: &str, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

fn error_reply(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests;
