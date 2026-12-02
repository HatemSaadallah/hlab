use super::*;

fn config(backend: Billing, resume: bool) -> SessionConfig {
    SessionConfig {
        agent_backend: AgentBackend::Claude,
        claude: "claude".into(),
        codex: "codex".into(),
        agy: "agy".into(),
        codex_model: None,
        agy_model: None,
        codex_thread_id: None,
        agy_session_id: None,
        hlab: "/bin/hlab".into(),
        project: "/proj".into(),
        card_id: "e0001".into(),
        session_id: "abc".into(),
        resume,
        model: Model::Sonnet,
        effort: Effort::High,
        permission_mode: PermissionMode::AcceptEdits,
        backend,
        mcp_servers: BTreeMap::new(),
        system_prompt: "contract".into(),
        skills: Default::default(),
    }
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let index = args.iter().position(|arg| arg == flag)?;
    args.get(index + 1).map(String::as_str)
}

#[test]
fn new_session_uses_its_id_and_routes_prompts_to_the_studio() {
    let args = config(Billing::Subscription, false).args();
    assert_eq!(flag_value(&args, "--session-id"), Some("abc"));
    assert_eq!(flag_value(&args, "--permission-prompt-tool"), Some("stdio"));
    assert_eq!(flag_value(&args, "--model"), Some("sonnet"));
    assert_eq!(flag_value(&args, "--effort"), Some("high"));
    assert_eq!(flag_value(&args, "--permission-mode"), Some("acceptEdits"));
    let settings: Value = serde_json::from_str(flag_value(&args, "--settings").unwrap()).unwrap();
    assert!(settings.get("apiKeyHelper").is_none());
    let ask = settings["permissions"]["ask"].as_array().unwrap();
    assert_eq!(ask[0], ASK_USER_TOOL);
    assert!(ask.contains(&json!("Bash(hlab run --target:*)")));
    assert!(ask.contains(&json!("mcp__hlab__message_substep")));
}

#[test]
fn skipping_prompts_still_routes_questions_to_the_researcher() {
    let mut session = config(Billing::Subscription, false);
    session.permission_mode = PermissionMode::BypassPermissions;
    let args = session.args();
    assert_eq!(
        flag_value(&args, "--permission-mode"),
        Some("bypassPermissions")
    );
    let settings: Value = serde_json::from_str(flag_value(&args, "--settings").unwrap()).unwrap();
    let ask = settings["permissions"]["ask"].as_array().unwrap();
    assert_eq!(ask[0], ASK_USER_TOOL);
    assert!(!ask.contains(&json!("Bash(hlab run --target:*)")));
}

#[test]
fn hlab_tools_never_wait_for_approval() {
    let args = config(Billing::Subscription, false).args();
    let settings: Value = serde_json::from_str(flag_value(&args, "--settings").unwrap()).unwrap();
    let allowed = settings["permissions"]["allow"].as_array().unwrap();
    assert!(allowed.contains(&json!("mcp__hlab__record_decision")));
    assert!(!allowed.contains(&json!(ASK_USER_TOOL)));
}

#[test]
fn resumed_session_uses_resume() {
    let args = config(Billing::Subscription, true).args();
    assert_eq!(flag_value(&args, "--resume"), Some("abc"));
    assert!(!args.contains(&"--session-id".to_string()));
}

#[test]
fn custom_mcp_servers_are_merged_with_hlab() {
    let mut config = config(Billing::Subscription, false);
    config.mcp_servers.insert(
        "filesystem".to_string(),
        json!({ "command": "node", "args": ["server.js"] }),
    );

    let args = config.args();
    let mcp: Value = serde_json::from_str(flag_value(&args, "--mcp-config").unwrap()).unwrap();

    assert_eq!(mcp["mcpServers"]["filesystem"]["command"], "node");
    assert_eq!(mcp["mcpServers"]["hlab"]["env"]["HLAB_CARD"], "e0001");
}

#[test]
fn api_backend_passes_the_key_helper_not_the_key() {
    let backend = Billing::Api {
        key_command: "secret-tool lookup service hlab".into(),
    };
    let args = config(backend, false).args();
    let settings: Value = serde_json::from_str(flag_value(&args, "--settings").unwrap()).unwrap();
    assert_eq!(settings["apiKeyHelper"], "secret-tool lookup service hlab");
}

#[test]
fn mcp_server_knows_project_and_card() {
    let args = config(Billing::Subscription, false).args();
    let mcp: Value = serde_json::from_str(flag_value(&args, "--mcp-config").unwrap()).unwrap();
    assert_eq!(mcp["mcpServers"]["hlab"]["env"]["HLAB_CARD"], "e0001");
}

#[test]
fn the_roles_skills_come_as_a_session_plugin_with_installed_packs_switched_off() {
    let mut session = config(Billing::Subscription, false);
    session.skills = SessionSkills {
        dir: Some("/proj/.hlab/state/skills/substeps".into()),
        names: vec!["test-driven-development".into()],
        missing: Vec::new(),
        claude_plugins_off: vec!["superpowers@claude-plugins-official".into()],
        claude_skills_hidden: vec!["project-rules".into()],
    };
    let args = session.args();
    assert_eq!(
        flag_value(&args, "--plugin-dir"),
        Some("/proj/.hlab/state/skills/substeps")
    );
    let settings: Value = serde_json::from_str(flag_value(&args, "--settings").unwrap()).unwrap();
    assert_eq!(
        settings["enabledPlugins"]["superpowers@claude-plugins-official"],
        false
    );
    assert_eq!(settings["skillOverrides"]["project-rules"], "off");
}

#[test]
fn without_skills_no_plugin_is_loaded_and_settings_stay_as_they_were() {
    let args = config(Billing::Subscription, false).args();
    assert!(!args.contains(&"--plugin-dir".to_string()));
    let settings: Value = serde_json::from_str(flag_value(&args, "--settings").unwrap()).unwrap();
    assert!(settings.get("enabledPlugins").is_none());
    assert!(settings.get("skillOverrides").is_none());
}
