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
use rlab_core::project::Project;

use rlab_core::project::decisions;
use rlab_core::project::plan::{self, Proposal};
use rlab_core::project::playbook::Playbook;

use rlab_core::types::{AgentBackend, Gate, Kind, StepKind};
use rlab_core::workflow::{self, Advanced};
use serde_json::{Value, json};

pub use rlab_core::agent::tools::ASK_TOOL;
pub const COMPLETE_TOOL: &str = "complete_step";
pub const BLOCKED_TOOL: &str = "report_blocked";
pub const PROPOSE_TOOL: &str = "propose_flow";
pub const DECISION_TOOL: &str = "record_decision";

const DECISION_DESCRIPTION: &str = "Add a decision you made to the project's decision log \
(research/decision-log.md), with the reason. Use it for every choice the plan did not dictate: \
a dataset split, a hyperparameter, a deviation from the paper, a library, a shortcut you took. \
The researcher and the checker read the log to understand why the work looks the way it does.";

const BLOCKED_DESCRIPTION: &str = "Report that the card cannot continue as planned: data or \
resources are missing, the budget cannot cover it, or the premise turned out wrong. The card \
waits for the researcher. Use this instead of improvising: never substitute synthetic or \
different data, a different metric, or a smaller experiment without asking.";

const COMPLETE_DESCRIPTION: &str = "Finish the card's current playbook step. rlab checks the \
step's required files and, for gate steps, the gate, then moves the card on and tells you \
what the next step needs. If it refuses, fix what it reports and call it again. You cannot \
complete the checker step: an independent checker reviews the card.";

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
        decision_tool_definition(),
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

pub fn ask_tool_definition() -> Value {
    rlab_core::agent::tools::ask_tool_definition()
}

pub fn complete_tool_definition() -> Value {
    json!({
        "name": COMPLETE_TOOL,
        "description": COMPLETE_DESCRIPTION,
        "inputSchema": {
            "type": "object",
            "properties": {
                "step": { "type": "string", "description": "Id of the step you finished." },
                "note": { "type": "string", "description": "One line on what you did." }
            },
            "required": ["step"]
        }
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
        Err(err) => tool_text(&format!("rlab could not reach the studio: {err}"), true),
    }
}

fn run_tool(context: &Context, name: &str, params: &Value) -> Value {
    match name {
        ASK_TOOL => ask(params),
        COMPLETE_TOOL => complete(context, params),
        BLOCKED_TOOL => blocked(context, params),
        DECISION_TOOL => record_decision(context, params),
        PROPOSE_TOOL => propose(context, params),
        other => crate::mcp_lead::call(context, other, params)
            .unwrap_or_else(|| tool_text(&format!("unknown tool {other}"), true)),
    }
}

pub fn propose_tool_definition() -> Value {
    let kinds: Vec<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
    let step_kinds: Vec<&str> = StepKind::PLANNABLE.iter().map(|kind| kind.name()).collect();
    let gates: Vec<&str> = Gate::PLANNABLE.iter().map(|gate| gate.id()).collect();
    let id = json!({ "type": "string", "pattern": "^[a-z0-9_-]+$" });
    let strings = json!({ "type": "array", "items": { "type": "string" } });
    let substep = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "id": id,
            "title": { "type": "string" },
            "kind": { "type": "string", "enum": step_kinds },
            "summary": { "type": "string" },
            "depends_on": strings,
            "produces": strings,
            "tools": strings,
            "ask": strings,
            "gate": { "type": "string", "enum": gates },
            "subagent": { "type": "string" }
        },
        "required": ["id", "title", "kind", "depends_on"]
    });
    json!({
        "name": PROPOSE_TOOL,
        "description": "Submit or revise the workflow during planning. Major steps group substeps; depends_on (required, [] for none) says which substeps must pass their checks first, so independent substeps run in parallel. rlab validates and saves it as a draft; it cannot start work. The researcher approves it in the studio.",
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "title": { "type": "string", "maxLength": 120, "description": "Concise workflow title." },
                "kind": { "type": "string", "enum": kinds },
                "summary": { "type": "string", "description": "Short explanation of the workflow and assumptions." },
                "phases": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": plan::proposal::MAX_MAJOR_STEPS,
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "id": id,
                            "title": { "type": "string" },
                            "summary": { "type": "string" },
                            "substeps": {
                                "type": "array",
                                "minItems": 1,
                                "maxItems": plan::proposal::MAX_SUBSTEPS,
                                "items": substep
                            }
                        },
                        "required": ["id", "title", "substeps"]
                    }
                }
            },
            "required": ["title", "kind", "phases"]
        }
    })
}

fn propose(context: &Context, params: &Value) -> Value {
    let (Some(root), Some(card)) = (&context.project, &context.card) else {
        return tool_text("No card is attached to this session.", true);
    };
    let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
    let proposal: Proposal = match serde_json::from_value(arguments) {
        Ok(proposal) => proposal,
        Err(err) => return tool_text(&format!("Invalid workflow proposal: {err}"), true),
    };
    match plan::propose(root, card, &proposal) {
        Ok(_) => tool_text(
            "The workflow is saved for review. Stop here: the researcher will ask for changes or approve it in the studio.",
            false,
        ),
        Err(err) => tool_text(&format!("rlab could not save the workflow: {err}"), true),
    }
}

pub fn decision_tool_definition() -> Value {
    json!({
        "name": DECISION_TOOL,
        "description": DECISION_DESCRIPTION,
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "decision": { "type": "string", "description": "What you decided, in one sentence." },
                "reason": { "type": "string", "description": "Why: the evidence or constraint behind it." }
            },
            "required": ["decision", "reason"]
        }
    })
}

fn record_decision(context: &Context, params: &Value) -> Value {
    let Some(root) = &context.project else {
        return tool_text("No project is attached to this session.", true);
    };
    let text = |field: &str| {
        params
            .pointer(&format!("/arguments/{field}"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let (decision, reason) = (text("decision"), text("reason"));
    if decision.is_empty() {
        return tool_text("Say what you decided.", true);
    }
    let entry = decisions::Entry {
        author: if crate::mcp_lead::is_lead(context) {
            decisions::Author::Lead
        } else {
            decisions::Author::Agent
        },
        task: context.card.as_deref(),
        what: &decision,
        why: Some(&reason),
    };
    match decisions::record(root, &entry) {
        Ok(()) => tool_text("Recorded in the decision log.", false),
        Err(err) => tool_text(
            &format!("rlab could not write the decision log: {err}"),
            true,
        ),
    }
}

pub fn blocked_tool_definition() -> Value {
    json!({
        "name": BLOCKED_TOOL,
        "description": BLOCKED_DESCRIPTION,
        "inputSchema": {
            "type": "object",
            "properties": { "reason": { "type": "string", "description": "What is missing or wrong, and what would unblock it." } },
            "required": ["reason"]
        }
    })
}

fn blocked(context: &Context, params: &Value) -> Value {
    let (Some(root), Some(card)) = (&context.project, &context.card) else {
        return tool_text("No card is attached to this session.", true);
    };
    let reason = params
        .pointer("/arguments/reason")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match workflow::block(root, card, reason) {
        Ok(()) => tool_text(
            "The card is blocked and waits for the researcher. Stop working on it and explain the problem in your reply.",
            false,
        ),
        Err(err) => tool_text(&format!("rlab could not update the card: {err}"), true),
    }
}

fn complete(context: &Context, params: &Value) -> Value {
    let (Some(root), Some(card)) = (&context.project, &context.card) else {
        return tool_text(
            "No card is attached to this session (RLAB_PROJECT/RLAB_CARD unset).",
            true,
        );
    };
    let step = params
        .pointer("/arguments/step")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match workflow::complete_step(root, card, step) {
        Ok(Ok(advanced)) => tool_text(&next_step_brief(root, card, &advanced), false),
        Ok(Err(refusal)) => tool_text(&format!("Step `{step}` is not complete: {refusal}."), true),
        Err(err) => tool_text(&format!("rlab could not update the card: {err}"), true),
    }
}

/// Tell the agent what the next step is and what it must produce.
fn next_step_brief(root: &std::path::Path, card_id: &str, advanced: &Advanced) -> String {
    let lookup = Project::load(root).ok().and_then(|project| {
        let card = project.card(card_id)?.clone();
        let playbook: Playbook = project.playbook(&card).ok()?;
        let index = playbook.step_index(&advanced.next_step)?;
        Some((card, playbook.steps[index].clone()))
    });
    let Some((card, step)) = lookup else {
        return format!("Done. The card is now on step `{}`.", advanced.next_step);
    };
    let mut brief = format!(
        "Done. Next step `{}`: {}. {}",
        step.id, step.title, step.summary
    );
    if !step.produces.is_empty() {
        let files: Vec<String> = step
            .produces
            .iter()
            .map(|t| t.replace("{id}", &card.meta.id))
            .collect();
        brief.push_str(&format!(" Must produce: {}.", files.join(", ")));
    }
    if !step.ask.is_empty() {
        brief.push_str(&format!(
            " Ask the researcher with ask_user: {}.",
            step.ask.join("; ")
        ));
    }
    if step.kind == rlab_core::types::StepKind::Check {
        brief.push_str(" This is the checker's step: stop and wait for its verdict.");
    }
    brief
}

fn ask(params: &Value) -> Value {
    let answer = params
        .pointer("/arguments/answer")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if answer.is_empty() {
        return tool_text(
            "No answer came back. Questions only work inside rlab studio; carry on without \
             deciding for the researcher, and note the open question in the card.",
            true,
        );
    }
    tool_text(&format!("The researcher answered: {answer}"), false)
}

pub fn tool_text(text: &str, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

fn error_reply(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(arguments: Value) -> Value {
        let request = json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": ASK_TOOL, "arguments": arguments }
        });
        handle(&Context::default(), &request).unwrap()["result"].clone()
    }

    #[test]
    fn answer_filled_by_the_studio_is_returned() {
        let result = call(json!({ "question": "Red or blue?", "answer": "blue" }));
        assert_eq!(result["isError"], false);
        assert!(
            result["content"][0]["text"]
                .as_str()
                .unwrap()
                .ends_with("blue")
        );
    }

    #[test]
    fn missing_answer_is_a_tool_error() {
        let result = call(json!({ "question": "Red or blue?" }));
        assert_eq!(result["isError"], true);
    }

    #[test]
    fn notifications_get_no_reply() {
        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(handle(&Context::default(), &note).is_none());
    }

    #[test]
    fn tools_list_offers_ask_user() {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let reply = handle(&Context::default(), &request).unwrap();
        assert_eq!(reply["result"]["tools"][0]["name"], ASK_TOOL);
        assert_eq!(reply["result"]["tools"][1]["name"], COMPLETE_TOOL);
        assert_eq!(reply["result"]["tools"][3]["name"], PROPOSE_TOOL);
    }

    #[test]
    fn workflow_proposal_schema_requires_explicit_substep_dependencies() {
        let schema = propose_tool_definition();
        let phases = &schema["inputSchema"]["properties"]["phases"]["items"];
        let substeps = &phases["properties"]["substeps"]["items"];

        assert_eq!(schema["inputSchema"]["required"][2], "phases");
        assert_eq!(substeps["properties"]["depends_on"]["type"], "array");
        assert!(
            substeps["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|value| value == "depends_on")
        );
    }

    #[test]
    fn only_the_lead_is_offered_the_lead_tools() {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let names = |card: &str| -> Vec<String> {
            let context = Context {
                card: Some(card.to_string()),
                ..Context::default()
            };
            handle(&context, &request).unwrap()["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tool| tool["name"].as_str().unwrap().to_string())
                .collect()
        };
        assert!(names(rlab_core::agent::LEAD_ID).contains(&"workflow_status".to_string()));
        assert!(!names("e0001-task").contains(&"workflow_status".to_string()));
    }

    #[test]
    fn codex_host_omits_dynamic_tools_from_mcp_list() {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let names = |card: &str| -> Vec<String> {
            let context = Context {
                card: Some(card.to_string()),
                host: Some(AgentBackend::Codex),
                ..Context::default()
            };
            handle(&context, &request).unwrap()["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tool| tool["name"].as_str().unwrap().to_string())
                .collect()
        };
        let worker_tools = names("e0001-task");
        assert!(!worker_tools.contains(&ASK_TOOL.to_string()));
        assert!(worker_tools.contains(&COMPLETE_TOOL.to_string()));
        assert!(worker_tools.contains(&PROPOSE_TOOL.to_string()));
        assert!(worker_tools.contains(&DECISION_TOOL.to_string()));

        let lead_tools = names(rlab_core::agent::LEAD_ID);
        assert!(!lead_tools.contains(&ASK_TOOL.to_string()));
        assert!(!lead_tools.contains(&"message_substep".to_string()));
        assert!(!lead_tools.contains(&"start_substep".to_string()));
        assert!(!lead_tools.contains(&"stop_substep".to_string()));
        assert!(lead_tools.contains(&"workflow_status".to_string()));
        assert!(lead_tools.contains(&"substep_details".to_string()));
        assert!(lead_tools.contains(&"commit_and_push".to_string()));
    }

    fn agy_lead_tools(studio_socket: Option<PathBuf>) -> Vec<Value> {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let context = Context {
            card: Some(rlab_core::agent::LEAD_ID.to_string()),
            host: Some(AgentBackend::Agy),
            studio_socket,
            ..Context::default()
        };
        handle(&context, &request).unwrap()["result"]["tools"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn names(tools: &[Value]) -> Vec<&str> {
        tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn agy_host_with_a_bridge_offers_studio_tools_without_studio_fields() {
        let tools = agy_lead_tools(Some(PathBuf::from("/tmp/studio.sock")));
        let offered = names(&tools);
        for name in [
            ASK_TOOL,
            "message_substep",
            "start_substep",
            "stop_substep",
            COMPLETE_TOOL,
        ] {
            assert!(offered.contains(&name), "{name} in {offered:?}");
        }
        for tool in &tools {
            let properties = &tool["inputSchema"]["properties"];
            assert!(properties.get("answer").is_none() && properties.get("result").is_none());
            assert!(tool.get("type").is_none());
        }
    }

    #[test]
    fn agy_host_without_a_bridge_leaves_studio_tools_out() {
        let tools = agy_lead_tools(None);
        let offered = names(&tools);
        assert!(!offered.contains(&ASK_TOOL));
        assert!(!offered.contains(&"start_substep"));
        assert!(offered.contains(&COMPLETE_TOOL));
        assert!(offered.contains(&"workflow_status"));
    }

    #[test]
    fn host_names_parse_to_backends() {
        assert_eq!(parse_host(Some("agy".into())), Some(AgentBackend::Agy));
        assert_eq!(parse_host(Some("codex".into())), Some(AgentBackend::Codex));
        assert_eq!(parse_host(Some("gemini".into())), None);
        assert_eq!(parse_host(None), None);
    }

    #[cfg(unix)]
    #[test]
    fn ask_user_through_the_bridge_returns_the_studio_answer() {
        use rlab_core::agent::agy::bridge::{BridgeEvent, StudioBridge};

        let studio = StudioBridge::listen(|event| {
            if let BridgeEvent::Call { request, call } = event {
                let mut input = request.arguments;
                input["answer"] = json!("blue");
                call.answer(&BridgeReply::Allowed { input }).unwrap();
            }
        })
        .unwrap();
        let context = Context {
            card: Some("e0001-task".to_string()),
            host: Some(AgentBackend::Agy),
            studio_socket: Some(studio.socket().to_path_buf()),
            ..Context::default()
        };
        let request = json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": ASK_TOOL, "arguments": { "question": "Red or blue?" } }
        });
        let result = handle(&context, &request).unwrap()["result"].clone();
        assert_eq!(result["isError"], false);
        assert_eq!(
            result["content"][0]["text"],
            "The researcher answered: blue"
        );
    }
}
