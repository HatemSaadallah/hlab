//! What Assay sends Codex: the `codex app-server` command line and JSON-RPC client
//! requests (handshake, threads, turns).

use serde_json::{Map, Value, json};

use crate::agent::LEAD_ID;
use crate::agent::session::SessionConfig;
use crate::agent::tools::codex_dynamic_tools;
use crate::types::{AgentBackend, Effort, PermissionMode};

/// Codex's `approvalPolicy` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ApprovalPolicy {
    Untrusted,
    OnRequest,
    Never,
}

impl ApprovalPolicy {
    fn as_str(self) -> &'static str {
        match self {
            ApprovalPolicy::Untrusted => "untrusted",
            ApprovalPolicy::OnRequest => "on-request",
            ApprovalPolicy::Never => "never",
        }
    }
}

/// Codex's `sandbox` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SandboxMode {
    ReadOnly,
    WorkspaceWrite,
    DangerFullAccess,
}

impl SandboxMode {
    fn as_str(self) -> &'static str {
        match self {
            SandboxMode::ReadOnly => "read-only",
            SandboxMode::WorkspaceWrite => "workspace-write",
            SandboxMode::DangerFullAccess => "danger-full-access",
        }
    }
}

/// How each studio permission mode maps onto Codex's approval policy and sandbox.
fn codex_permissions(mode: PermissionMode) -> (ApprovalPolicy, SandboxMode) {
    match mode {
        PermissionMode::BypassPermissions => (ApprovalPolicy::Never, SandboxMode::DangerFullAccess),
        PermissionMode::Ask => (ApprovalPolicy::Untrusted, SandboxMode::WorkspaceWrite),
        PermissionMode::AcceptEdits => (ApprovalPolicy::OnRequest, SandboxMode::WorkspaceWrite),
        PermissionMode::Plan => (ApprovalPolicy::OnRequest, SandboxMode::ReadOnly),
    }
}

/// CLI arguments for `codex app-server`, attaching `rlab mcp` with `RLAB_HOST=codex`.
pub(super) fn codex_args(config: &SessionConfig) -> Vec<String> {
    let rlab = toml_string(&config.rlab.display().to_string());
    let project = toml_string(&config.project.display().to_string());
    let card = toml_string(&config.card_id);
    let host = toml_string(AgentBackend::Codex.as_str());
    vec![
        "app-server".to_string(),
        "-c".to_string(),
        format!("mcp_servers.rlab.command={rlab}"),
        "-c".to_string(),
        "mcp_servers.rlab.args=[\"mcp\"]".to_string(),
        "-c".to_string(),
        format!(
            "mcp_servers.rlab.env={{RLAB_PROJECT={project}, RLAB_CARD={card}, RLAB_HOST={host}}}"
        ),
        // Assay's own tools are how the agent reports back (complete_step, a workflow
        // revision); Assay refuses what it should not allow. Without this, newer Codex asks
        // to approve each call, and the studio's answer turned it into "user rejected".
        "-c".to_string(),
        "mcp_servers.rlab.default_tools_approval_mode=\"approve\"".to_string(),
    ]
}

fn toml_string(value: &str) -> String {
    toml::Value::String(value.to_string()).to_string()
}

pub(super) fn initialize_request(id: u64) -> String {
    rpc_request(
        id,
        "initialize",
        json!({
            "clientInfo": { "name": "rlab", "version": env!("CARGO_PKG_VERSION") },
            "capabilities": { "experimentalApi": true }
        }),
    )
}

pub(super) fn initialized_notification() -> String {
    json!({ "jsonrpc": "2.0", "method": "initialized" }).to_string()
}

/// Extra folders Codex reads skills from, one folder per skill inside each.
pub(super) fn skill_roots_request(id: u64, roots: &[std::path::PathBuf]) -> String {
    rpc_request(id, "skills/extraRoots/set", json!({ "extraRoots": roots }))
}

pub(super) fn model_list_request(id: u64) -> String {
    rpc_request(id, "model/list", json!({}))
}

pub(super) fn thread_start_request(id: u64, config: &SessionConfig, model: Option<&str>) -> String {
    let mut params = common_thread_params(config, model);
    let is_lead = config.card_id == LEAD_ID;
    params.insert(
        "dynamicTools".to_string(),
        Value::Array(codex_dynamic_tools(is_lead)),
    );
    rpc_request(id, "thread/start", Value::Object(params))
}

/// Resuming keeps the thread's dynamic tools, so they are not sent again.
pub(super) fn thread_resume_request(
    id: u64,
    thread_id: &str,
    config: &SessionConfig,
    model: Option<&str>,
) -> String {
    let mut params = common_thread_params(config, model);
    params.insert("threadId".to_string(), json!(thread_id));
    rpc_request(id, "thread/resume", Value::Object(params))
}

fn common_thread_params(config: &SessionConfig, model: Option<&str>) -> Map<String, Value> {
    let (approval, sandbox) = codex_permissions(config.permission_mode);
    let mut params = Map::new();
    params.insert("cwd".to_string(), json!(config.project));
    params.insert("approvalPolicy".to_string(), json!(approval.as_str()));
    params.insert("sandbox".to_string(), json!(sandbox.as_str()));
    // Research work installs packages and downloads data, which the workspace-write
    // sandbox blocks unless network access is switched on.
    if sandbox == SandboxMode::WorkspaceWrite {
        params.insert(
            "config".to_string(),
            json!({ "sandbox_workspace_write": { "network_access": true } }),
        );
    }
    params.insert(
        "developerInstructions".to_string(),
        json!(codex_instructions(&config.system_prompt)),
    );
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        params.insert("model".to_string(), json!(model));
    }
    params
}

fn codex_instructions(system_prompt: &str) -> String {
    format!(
        "{system_prompt}\n\n## Tool names in Codex\n\
         Where instructions above name `mcp__rlab__<tool>`, call the matching `<tool>` \
         tool (`ask_user` and any lead studio actions are provided directly; other tools \
         come from the `rlab` MCP server)."
    )
}

pub(super) fn turn_start_request(
    id: u64,
    thread_id: &str,
    text: &str,
    effort: Effort,
    model: Option<&str>,
) -> String {
    let mut params = Map::new();
    params.insert("threadId".to_string(), json!(thread_id));
    params.insert("input".to_string(), text_input(text));
    if let Some(effort) = effort.flag() {
        params.insert("effort".to_string(), json!(effort));
    }
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        params.insert("model".to_string(), json!(model));
    }
    rpc_request(id, "turn/start", Value::Object(params))
}

pub(super) fn turn_steer_request(
    id: u64,
    thread_id: &str,
    expected_turn_id: &str,
    text: &str,
) -> String {
    rpc_request(
        id,
        "turn/steer",
        json!({
            "threadId": thread_id,
            "expectedTurnId": expected_turn_id,
            "input": text_input(text)
        }),
    )
}

pub(super) fn turn_interrupt_request(id: u64, thread_id: &str, turn_id: &str) -> String {
    rpc_request(
        id,
        "turn/interrupt",
        json!({ "threadId": thread_id, "turnId": turn_id }),
    )
}

fn text_input(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

fn rpc_request(id: u64, method: &str, params: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::codex::test_config;
    use crate::agent::tools::ASK_TOOL;

    fn params_of(line: &str) -> Value {
        let message: Value = serde_json::from_str(line).unwrap();
        message["params"].clone()
    }

    fn thread_start_for(mode: PermissionMode) -> Value {
        let mut config = test_config();
        config.permission_mode = mode;
        params_of(&thread_start_request(3, &config, Some("gpt-6.1-sol")))
    }

    #[test]
    fn codex_args_attach_rlab_mcp_with_codex_host() {
        let mut config = test_config();
        config.rlab = "/usr/local/bin/rlab".into();
        let args = codex_args(&config);
        assert_eq!(args[0], "app-server");
        let joined = args.join(" ");
        assert!(joined.contains("mcp_servers.rlab.command=\"/usr/local/bin/rlab\""));
        assert!(joined.contains("mcp_servers.rlab.default_tools_approval_mode=\"approve\""));
        assert!(joined.contains("RLAB_HOST=\"codex\""));
        assert!(joined.contains("RLAB_CARD=\"e0001\""));
        assert!(joined.contains("RLAB_PROJECT=\"/proj/my study\""));
    }

    #[test]
    fn bypass_mode_runs_without_sandbox_or_approvals() {
        let params = thread_start_for(PermissionMode::BypassPermissions);
        assert_eq!(params["approvalPolicy"], "never");
        assert_eq!(params["sandbox"], "danger-full-access");
        assert!(params.get("config").is_none());
    }

    #[test]
    fn workspace_write_modes_switch_network_access_on() {
        for (mode, approval) in [
            (PermissionMode::AcceptEdits, "on-request"),
            (PermissionMode::Ask, "untrusted"),
        ] {
            let params = thread_start_for(mode);
            assert_eq!(params["approvalPolicy"], approval);
            assert_eq!(params["sandbox"], "workspace-write");
            assert_eq!(
                params["config"]["sandbox_workspace_write"]["network_access"],
                true
            );
        }
    }

    #[test]
    fn plan_mode_is_read_only_without_network_override() {
        let params = thread_start_for(PermissionMode::Plan);
        assert_eq!(params["approvalPolicy"], "on-request");
        assert_eq!(params["sandbox"], "read-only");
        assert!(params.get("config").is_none());
    }

    #[test]
    fn thread_start_carries_cwd_model_instructions_and_dynamic_tools() {
        let params = thread_start_for(PermissionMode::AcceptEdits);
        assert_eq!(params["cwd"], "/proj/my study");
        assert_eq!(params["model"], "gpt-6.1-sol");
        assert!(
            params["developerInstructions"]
                .as_str()
                .unwrap()
                .starts_with("contract")
        );
        assert_eq!(params["dynamicTools"][0]["name"], ASK_TOOL);
    }

    #[test]
    fn lead_thread_gets_studio_control_tools() {
        let mut config = test_config();
        config.card_id = LEAD_ID.to_string();
        let params = params_of(&thread_start_request(3, &config, None));
        assert_eq!(params["dynamicTools"].as_array().unwrap().len(), 4);
        assert!(params.get("model").is_none());
    }

    #[test]
    fn thread_resume_names_the_thread_and_omits_dynamic_tools() {
        let params = params_of(&thread_resume_request(4, "thr_9", &test_config(), None));
        assert_eq!(params["threadId"], "thr_9");
        assert!(params.get("dynamicTools").is_none());
        assert_eq!(params["sandbox"], "workspace-write");
    }

    #[test]
    fn turn_start_sends_text_input_with_optional_effort_and_model() {
        let line = turn_start_request(5, "thr_1", "Begin.", Effort::High, Some("gpt-6.1-sol"));
        let message: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(message["method"], "turn/start");
        assert_eq!(message["id"], 5);
        let params = &message["params"];
        assert_eq!(params["threadId"], "thr_1");
        assert_eq!(
            params["input"],
            json!([{ "type": "text", "text": "Begin." }])
        );
        assert_eq!(params["effort"], "high");
        assert_eq!(params["model"], "gpt-6.1-sol");

        let plain = params_of(&turn_start_request(6, "thr_1", "Go", Effort::Default, None));
        assert!(plain.get("effort").is_none());
        assert!(plain.get("model").is_none());
    }

    #[test]
    fn steer_and_interrupt_name_the_running_turn() {
        let steer = params_of(&turn_steer_request(7, "thr_1", "turn_2", "Also log it."));
        assert_eq!(steer["expectedTurnId"], "turn_2");
        assert_eq!(steer["input"][0]["text"], "Also log it.");

        let interrupt = params_of(&turn_interrupt_request(8, "thr_1", "turn_2"));
        assert_eq!(
            interrupt,
            json!({ "threadId": "thr_1", "turnId": "turn_2" })
        );
    }
}
