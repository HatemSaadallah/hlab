use super::*;
use crate::mcp_lead::REVISION_TOOL;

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
    assert!(names(hlab_core::agent::LEAD_ID).contains(&"workflow_status".to_string()));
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

    let lead_tools = names(hlab_core::agent::LEAD_ID);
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
        card: Some(hlab_core::agent::LEAD_ID.to_string()),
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
    use hlab_core::agent::agy::bridge::{BridgeEvent, StudioBridge};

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

fn project_with_card(card_id: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let card = format!(
        "---\nid: {card_id}\nkind: feature\ntitle: Loader\nplaybook: feature\nstep: implement\nstatus: implement\n---\n"
    );
    let path = hlab_core::project::layout::cards_dir(dir.path()).join(format!("{card_id}.md"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, card).unwrap();
    dir
}

fn eta_call(dir: &tempfile::TempDir, card_id: &str, arguments: Value) -> Value {
    let context = Context {
        project: Some(dir.path().to_path_buf()),
        card: Some(card_id.to_string()),
        ..Context::default()
    };
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": ETA_TOOL, "arguments": arguments }
    });
    handle(&context, &request).unwrap()["result"].clone()
}

#[test]
fn an_agents_eta_is_recorded_in_its_substeps_trace() {
    let dir = project_with_card("f0001-loader");
    let result = eta_call(
        &dir,
        "f0001-loader",
        json!({ "minutes_left": 45, "note": "two runs" }),
    );
    assert_eq!(result["isError"], false);
    let project = hlab_core::project::Project::load(dir.path()).unwrap();
    let trace = project.trace("f0001-loader").unwrap();
    let last = trace.last().unwrap();
    assert_eq!(last.step, "implement");
    assert_eq!(
        last.kind,
        hlab_core::project::trace::TraceKind::Estimate {
            minutes_left: 45,
            note: "two runs".to_string()
        }
    );
}

fn tool_call(dir: &std::path::Path, card: &str, name: &str, arguments: Value) -> Value {
    let context = Context {
        project: Some(dir.to_path_buf()),
        card: Some(card.to_string()),
        ..Context::default()
    };
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": name, "arguments": arguments }
    });
    handle(&context, &request).unwrap()["result"].clone()
}

/// A project whose workflow (prepare data, then train) is approved.
fn approved_workflow() -> tempfile::TempDir {
    use hlab_core::project::plan;
    let dir = tempfile::tempdir().unwrap();
    hlab_core::project::scaffold::init(dir.path(), None).unwrap();
    let workflow = json!({
        "title": "Train", "kind": "experiment",
        "phases": [{ "id": "main", "title": "Main", "substeps": [
            { "id": "data", "title": "Prepare data", "kind": "work", "depends_on": [] },
            { "id": "train", "title": "Train", "kind": "work", "depends_on": ["data"] }
        ]}]
    });
    let proposal: plan::Proposal = serde_json::from_value(workflow).unwrap();
    let planner = plan::start_planning(dir.path(), "Prepare data, then train").unwrap();
    let revision = plan::save_draft(dir.path(), &planner.meta.id, &proposal).unwrap();
    plan::approve(dir.path(), &planner.meta.id, &revision).unwrap();
    dir
}

#[test]
fn the_lead_starts_a_revision_and_its_planner_submits_the_change() {
    use hlab_core::project::plan;
    let dir = approved_workflow();
    let lead = hlab_core::agent::LEAD_ID;
    let request = json!({ "request": "Rewrite the data step as a notebook" });
    let started = tool_call(dir.path(), lead, REVISION_TOOL, request);
    assert_eq!(started["isError"], false, "{started}");
    let project = hlab_core::project::Project::load(dir.path()).unwrap();
    let planner = plan::active_planner(&project).unwrap().meta.id.clone();
    assert!(plan::revision::is_revision_planner(
        project.card(&planner).unwrap()
    ));

    let change = json!({
        "summary": "Use a notebook for the data step.",
        "workflow": {
            "title": "Train", "kind": "experiment",
            "phases": [{ "id": "main", "title": "Main", "substeps": [
                { "id": "data", "title": "Prepare data", "kind": "work", "summary": "As notebooks/data.ipynb", "depends_on": [] },
                { "id": "train", "title": "Train", "kind": "work", "depends_on": ["data"] }
            ]}]
        },
        "verdicts": [
            { "substep": "data", "verdict": "redo", "reason": "Move the code to notebooks/data.ipynb" },
            { "substep": "train", "verdict": "keep" }
        ]
    });
    let saved = tool_call(dir.path(), &planner, SUBMIT_REVISION_TOOL, change);
    assert_eq!(saved["isError"], false, "{saved}");
    assert!(
        plan::revision::load_draft(dir.path(), &planner)
            .unwrap()
            .is_some()
    );

    let incomplete = json!({ "summary": "x", "workflow": { "title": "Train", "kind": "experiment", "phases": [{ "id": "main", "title": "Main", "substeps": [{ "id": "data", "title": "Prepare data", "kind": "work", "depends_on": [] }]}]}, "verdicts": [] });
    let refused = tool_call(dir.path(), &planner, SUBMIT_REVISION_TOOL, incomplete);
    assert_eq!(refused["isError"], true);
    assert!(
        refused["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("verdict")
    );
}

#[test]
fn only_the_lead_can_ask_for_a_revision() {
    let dir = approved_workflow();
    let request = json!({ "request": "Use notebooks" });
    let refused = tool_call(dir.path(), "e0001-task", REVISION_TOOL, request);
    assert_eq!(refused["isError"], true);
}

#[test]
fn an_eta_in_the_wrong_unit_is_refused() {
    let dir = project_with_card("f0001-loader");
    let result = eta_call(&dir, "f0001-loader", json!({ "minutes_left": 600_000 }));
    assert_eq!(result["isError"], true);
    let project = hlab_core::project::Project::load(dir.path()).unwrap();
    assert!(project.trace("f0001-loader").unwrap().is_empty());
}
