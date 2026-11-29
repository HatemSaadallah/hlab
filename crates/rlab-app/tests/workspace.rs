use std::fs;
use std::path::Path;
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

/// A workspace with one card at `status` whose agent is a stand-in that takes messages
/// and never answers, started and between turns.
#[cfg(unix)]
fn workspace_with_idle_agent(status: &str) -> (tempfile::TempDir, Workspace) {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    for dir in [".rlab/cards", ".rlab/generated", "bin"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    // A checker that does nothing, so a card in review never starts a real one.
    let config = "[agents]\nmax_sessions = 2\n[check]\ncheckers = [\"none\"]\n[checkers.none]\nbackend = \"command\"\ncommand = [\"false\"]\n";
    fs::write(root.join(".rlab/rlab.toml"), config).unwrap();
    let playbook = "id = \"e1\"\ntitle = \"e1\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n[[steps]]\nid = \"check\"\ntitle = \"Check\"\nkind = \"check\"\nsummary = \"\"\n";
    fs::write(root.join(".rlab/generated/e1.toml"), playbook).unwrap();
    let card = format!(
        "---\nid: e1\nkind: experiment\ntitle: e1\nplaybook: e1\nstep: work\nstatus: {status}\n---\n"
    );
    fs::write(root.join(".rlab/cards/e1.md"), card).unwrap();
    let agent = root.join("bin/agent");
    fs::write(&agent, "#!/bin/sh\ncat > /dev/null\n").unwrap();
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.agents.binaries.claude = agent;
    workspace.command("e1", rlab_app::agents::AgentCommand::Start);
    workspace.agents.live.get_mut("e1").unwrap().busy_since = None;
    (folder, workspace)
}

/// End the agent's turn as a finished turn would, then let one tick decide.
#[cfg(unix)]
fn end_turn(workspace: &mut Workspace) -> u32 {
    let live = workspace.agents.live.get_mut("e1").unwrap();
    live.busy_since = None;
    live.turn_ended = true;
    workspace.tick();
    workspace.agents.live["e1"].nudges
}

#[cfg(unix)]
#[test]
fn an_agent_that_stops_before_finishing_is_asked_to_carry_on_at_most_twice() {
    let (_folder, mut workspace) = workspace_with_idle_agent("implement");
    assert_eq!(end_turn(&mut workspace), 1);
    assert_eq!(end_turn(&mut workspace), 2);
    assert_eq!(end_turn(&mut workspace), rlab_app::workspace::MAX_NUDGES);
    workspace
        .agents
        .live
        .get_mut("e1")
        .unwrap()
        .send("Use five seeds");
    assert_eq!(
        end_turn(&mut workspace),
        1,
        "the researcher's message resets the count"
    );
}

#[cfg(unix)]
#[test]
fn an_agent_whose_substep_is_being_checked_is_left_alone() {
    let (_folder, mut workspace) = workspace_with_idle_agent("check");
    assert_eq!(end_turn(&mut workspace), 0);
}

#[cfg(unix)]
#[test]
fn a_workflow_substep_still_in_plan_status_is_also_asked_to_carry_on() {
    // Workflow substeps keep `plan` while their agent works; only the checker moves them on.
    let (_folder, mut workspace) = workspace_with_idle_agent("plan");
    assert_eq!(end_turn(&mut workspace), 1);
}

/// A workflow with two ready substeps whose agents never ran.
fn two_ready_substeps(root: &Path) {
    fs::create_dir_all(root.join(".rlab/cards")).unwrap();
    fs::create_dir_all(root.join(".rlab/generated")).unwrap();
    let manifest = serde_json::json!({
        "id": "workflow-1",
        "prompt": "Test",
        "cards": { "a": "e0001-a", "b": "e0002-b" },
        "proposal": {
            "title": "Test", "kind": "experiment", "summary": "",
            "phases": [{
                "id": "main", "title": "Main", "summary": "",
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
        let playbook = format!(
            "id = \"{id}\"\ntitle = \"{id}\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n"
        );
        fs::write(root.join(format!(".rlab/generated/{id}.toml")), playbook).unwrap();
        let card = format!(
            "---\nid: {id}\nkind: experiment\ntitle: {id}\nplaybook: {id}\nstep: work\nstatus: plan\n---\n"
        );
        fs::write(root.join(format!(".rlab/cards/{id}.md")), card).unwrap();
    }
}

#[test]
fn abandoning_holds_the_workflow_agents_until_the_cards_are_written() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    two_ready_substeps(root);
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    // Stand-ins: if anything started, it would show as a live or queued agent.
    workspace.agents.binaries = rlab_app::agents::live::AgentBinaries {
        claude: "/bin/false".into(),
        codex: "/bin/false".into(),
        agy: "/bin/false".into(),
        skill_homes: Default::default(),
    };
    // The cards are written as abandoned off the workspace thread, maybe after a wait for
    // the project lock; ticks keep running meanwhile.
    workspace.discard_workflow_agents();
    workspace.tick();
    workspace.tick();
    assert!(
        workspace.agents.live.is_empty(),
        "an abandoned substep started again"
    );
    assert!(workspace.agents.queue.is_empty());
}

/// A stand-in agent program that stays alive and never answers.
fn idle_agent(root: &Path) -> rlab_app::agents::live::AgentBinaries {
    use std::os::unix::fs::PermissionsExt;
    let agent = root.join("agent.sh");
    fs::write(&agent, "#!/bin/sh\ncat > /dev/null\n").unwrap();
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
    rlab_app::agents::live::AgentBinaries {
        claude: agent.clone(),
        codex: agent.clone(),
        agy: agent,
        skill_homes: Default::default(),
    }
}

fn set_status(root: &Path, card: &str, status: &str) {
    let path = root.join(format!(".rlab/cards/{card}.md"));
    let text = fs::read_to_string(&path).unwrap();
    let text = text.replace("status: plan", &format!("status: {status}"));
    fs::write(&path, text).unwrap();
}

#[test]
fn starting_a_blocked_substep_again_puts_it_back_to_work() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    two_ready_substeps(root);
    set_status(root, "e0001-a", "blocked");
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.agents.binaries = idle_agent(root);
    workspace.command(
        "e0001-a",
        rlab_app::agents::AgentCommand::StartWith("Carry on.".into()),
    );
    workspace.reload();
    let card = workspace.project.as_ref().unwrap().card("e0001-a").unwrap();
    assert_eq!(card.meta.status, rlab_core::types::Status::Implement);
}

#[test]
fn a_working_agent_on_a_blocked_card_shows_as_working() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    two_ready_substeps(root);
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.agents.binaries = idle_agent(root);
    workspace.command(
        "e0001-a",
        rlab_app::agents::AgentCommand::StartWith("Go.".into()),
    );
    // The card says blocked (as an agent reported) while its agent works.
    set_status(root, "e0001-a", "blocked");
    workspace.reload();
    let statuses = rlab_app::graph::substep_statuses(
        workspace.workflow.as_ref().unwrap(),
        workspace.project.as_ref().unwrap(),
        &workspace.agents,
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    );
    assert_eq!(statuses["a"], rlab_app::graph::SubstepStatus::Working);
}
