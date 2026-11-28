use std::fs;
use std::sync::Arc;

use rlab_app::workspace::Workspace;
use rlab_core::types::AgentBackend;

#[test]
fn reload_selects_a_remaining_card_when_the_selection_is_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let cards = folder.path().join(".rlab/cards");
    fs::create_dir_all(&cards).unwrap();
    for id in ["first", "second"] {
        let fixture = format!(
            "---\nid: {id}\nkind: experiment\ntitle: Example\nplaybook: experiment\nstep: prereg\nstatus: implement\n---\n"
        );
        fs::write(cards.join(format!("{id}.md")), fixture).unwrap();
    }
    let mut workspace = Workspace::open(folder.path(), Arc::new(|| {}));
    workspace.select_card("second");
    assert_eq!(workspace.view.as_ref().unwrap().card_id, "second");
    fs::remove_file(cards.join("second.md")).unwrap();
    workspace.reload();
    assert_eq!(workspace.view.as_ref().unwrap().card_id, "first");
    assert_eq!(workspace.selection.card.as_deref(), Some("first"));
    assert!(!workspace.progress.contains_key("second"));
    assert!(workspace.error.is_none());
}

#[test]
fn resumable_agents_includes_interrupted_and_ready_substeps_without_duplicates() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::create_dir_all(root.join(".rlab/cards")).unwrap();
    fs::create_dir_all(root.join(".rlab/generated")).unwrap();
    let manifest = serde_json::json!({
        "id": "workflow-1",
        "prompt": "Test",
        "cards": { "a": "e0001-a", "b": "e0002-b", "c": "e0003-c" },
        "proposal": {
            "title": "Test",
            "kind": "experiment",
            "summary": "",
            "phases": [{
                "id": "main",
                "title": "Main",
                "summary": "",
                "substeps": [
                    { "id": "a", "title": "A", "kind": "work", "depends_on": [] },
                    { "id": "b", "title": "B", "kind": "work", "depends_on": [] },
                    { "id": "c", "title": "C", "kind": "work", "depends_on": ["a"] }
                ]
            }]
        }
    });
    fs::write(
        root.join(".rlab/workflow.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    for (id, status) in [
        ("e0001-a", "implement"),
        ("e0002-b", "done"),
        ("e0003-c", "implement"),
    ] {
        fs::write(
            root.join(format!(".rlab/generated/{id}.toml")),
            format!(
                "id = \"{id}\"\ntitle = \"{id}\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n[[steps]]\nid = \"check\"\ntitle = \"Check\"\nkind = \"check\"\nsummary = \"\"\n"
            ),
        )
        .unwrap();
        fs::write(
            root.join(format!(".rlab/cards/{id}.md")),
            format!(
                "---\nid: {id}\nkind: experiment\ntitle: {id}\nplaybook: {id}\nstep: work\nstatus: {status}\n---\n"
            ),
        )
        .unwrap();
    }
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.interrupted.pending = vec!["e0001-a".to_string(), "lead".to_string()];

    let resumable = workspace.resumable_agents();
    assert_eq!(resumable, vec!["e0001-a".to_string(), "lead".to_string()]);
    assert!(!resumable.contains(&"e0002-b".to_string()));
    assert!(!resumable.contains(&"e0003-c".to_string()));
}

#[test]
fn tick_does_not_auto_spawn_cards_with_saved_sessions_or_pending_resume() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::create_dir_all(root.join(".rlab/cards")).unwrap();
    fs::create_dir_all(root.join(".rlab/generated")).unwrap();
    let manifest = serde_json::json!({
        "id": "workflow-1",
        "prompt": "Test",
        "cards": { "a": "e0001-a", "b": "e0002-b" },
        "proposal": {
            "title": "Test",
            "kind": "experiment",
            "summary": "",
            "phases": [{
                "id": "main",
                "title": "Main",
                "summary": "",
                "substeps": [
                    { "id": "a", "title": "A", "kind": "work", "depends_on": [] },
                    { "id": "b", "title": "B", "kind": "work", "depends_on": [] }
                ]
            }]
        }
    });
    fs::write(
        root.join(".rlab/workflow.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    for id in ["e0001-a", "e0002-b"] {
        fs::write(
            root.join(format!(".rlab/generated/{id}.toml")),
            format!(
                "id = \"{id}\"\ntitle = \"{id}\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n[[steps]]\nid = \"check\"\ntitle = \"Check\"\nkind = \"check\"\nsummary = \"\"\n"
            ),
        )
        .unwrap();
        fs::write(
            root.join(format!(".rlab/cards/{id}.md")),
            format!(
                "---\nid: {id}\nkind: experiment\ntitle: {id}\nplaybook: {id}\nstep: work\nstatus: implement\n---\n"
            ),
        )
        .unwrap();
    }
    // e0001-a already has a saved Claude session; e0002-b is marked interrupted.
    rlab_core::agent::registry::save_claude_session(root, "e0001-a", "saved-session").unwrap();
    fs::create_dir_all(root.join(".rlab/state")).unwrap();
    fs::write(root.join(".rlab/state/working.json"), r#"["e0002-b"]"#).unwrap();

    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.tick();

    assert!(
        workspace.agents.live.is_empty(),
        "reopened cards with saved sessions or pending resume must not auto-spawn idle"
    );
    assert!(workspace.agents.queue.is_empty());
    assert_eq!(
        workspace.resumable_agents(),
        vec!["e0002-b".to_string(), "e0001-a".to_string()]
    );
}

#[test]
fn stop_command_removes_card_from_queue_and_clears_first_prompt() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::create_dir_all(root.join(".rlab/cards")).unwrap();
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.agents.queue.push_back("e0001-a".to_string());
    workspace.agents.first_prompts.insert(
        "e0001-a".to_string(),
        rlab_app::agents::FirstPrompt::Researcher("Continue".to_string()),
    );

    workspace.command("e0001-a", rlab_app::agents::AgentCommand::Stop);

    assert!(!workspace.agents.is_queued("e0001-a"));
    assert!(!workspace.agents.first_prompts.contains_key("e0001-a"));
}

#[test]
fn resume_prompt_includes_latest_failed_check_findings() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let checks_dir = root.join(".rlab/checks/r0003");
    fs::create_dir_all(&checks_dir).unwrap();
    let record = rlab_core::checker::verdict::CheckRecord {
        number: 1,
        card: "r0003".into(),
        passed: false,
        reviewed: Default::default(),
        results: vec![rlab_core::checker::verdict::CheckerResult {
            checker: "codex".into(),
            passed: false,
            verdict: rlab_core::checker::verdict::Verdict {
                verdict: "fail".into(),
                summary: "One major scope issue.".into(),
                findings: vec![rlab_core::checker::verdict::Finding {
                    severity: rlab_core::types::Severity::Major,
                    file: "research/papers/background-notes.md".into(),
                    line: Some(400),
                    message: "Unsupported scope exclusion.".into(),
                    suggested_fix: "Mark as proposed pending r0004.".into(),
                }],
            },
        }],
    };
    fs::write(
        checks_dir.join("001.json"),
        serde_json::to_string_pretty(&record).unwrap(),
    )
    .unwrap();
    let card = rlab_core::project::card::Card {
        meta: rlab_core::project::card::CardMeta {
            id: "r0003".into(),
            kind: rlab_core::types::Kind::Reproduce,
            title: "Background".into(),
            playbook: "r0003".into(),
            step: "work".into(),
            status: rlab_core::types::Status::Implement,
            gates: Default::default(),
            baseline: None,
            parent: None,
            links: vec![],
            bound_hash: None,
            questions: vec![],
            budget_hours: None,
        },
        body: String::new(),
    };

    let prompt = rlab_app::agents::resume_prompt_for(root, &card);
    assert!(prompt.contains(".rlab/checks/r0003/001.md"), "{prompt}");
    assert!(prompt.contains("background-notes.md:400"), "{prompt}");
    assert!(prompt.contains("complete the `work` step"), "{prompt}");
}

fn project_with_config(config: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir_all(folder.path().join(".rlab/cards")).unwrap();
    fs::write(folder.path().join(".rlab/rlab.toml"), config).unwrap();
    folder
}

#[test]
fn a_substep_backend_is_saved_as_an_override_and_logged() {
    let folder = project_with_config("[agents]\nruns_on = \"claude\"\n");
    let mut workspace = Workspace::open(folder.path(), Arc::new(|| {}));

    workspace.set_substep_backend("e0001-a", AgentBackend::Codex);

    assert_eq!(workspace.error, None);
    let settings = rlab_core::project::settings::load(folder.path()).unwrap();
    assert_eq!(settings.backend_for("e0001-a"), AgentBackend::Codex);
    assert_eq!(settings.backend_for("e0002-b"), AgentBackend::Claude);
    let log = fs::read_to_string(rlab_core::project::decisions::path(folder.path())).unwrap();
    assert!(
        log.contains("Set this agent to run on Codex (was Claude)"),
        "{log}"
    );
}

#[test]
fn choosing_the_project_default_for_a_substep_clears_its_override() {
    let folder = project_with_config("[agents.substeps]\ne0001-a = \"agy\"\n");
    let mut workspace = Workspace::open(folder.path(), Arc::new(|| {}));

    workspace.set_substep_backend("e0001-a", AgentBackend::Claude);

    let settings = rlab_core::project::settings::load(folder.path()).unwrap();
    assert!(settings.substeps.is_empty());
}

#[test]
fn an_unreadable_settings_file_stops_a_backend_change_and_is_kept() {
    let broken = "[agents\nruns_on = \"claude\"\n";
    let folder = project_with_config(broken);
    let mut workspace = Workspace::open(folder.path(), Arc::new(|| {}));

    workspace.set_substep_backend("e0001-a", AgentBackend::Codex);
    workspace.set_project_backend(AgentBackend::Codex);

    assert!(workspace.error.is_some());
    let text = fs::read_to_string(folder.path().join(".rlab/rlab.toml")).unwrap();
    assert_eq!(text, broken);
}

#[test]
fn the_project_default_backend_changes_without_touching_overrides() {
    let folder = project_with_config("[agents.substeps]\ne0001-a = \"agy\"\n");
    let mut workspace = Workspace::open(folder.path(), Arc::new(|| {}));

    workspace.set_project_backend(AgentBackend::Codex);

    let settings = rlab_core::project::settings::load(folder.path()).unwrap();
    assert_eq!(settings.runs_on, AgentBackend::Codex);
    assert_eq!(settings.backend_for("e0001-a"), AgentBackend::Agy);
}
