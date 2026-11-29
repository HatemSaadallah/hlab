//! "Stop all agents" and what is left on screen after a plan is discarded.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use rlab_app::agents::{AgentCommand, LEAD_ID};
use rlab_app::workspace::Workspace;

/// A project with substep cards `e1` and `e2` and one session slot, whose agent is a
/// stand-in that takes messages and never answers.
#[cfg(unix)]
fn one_slot_workspace() -> (tempfile::TempDir, Workspace) {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    for dir in [".rlab/cards", ".rlab/generated", "bin"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join(".rlab/rlab.toml"), "[agents]\nmax_sessions = 1\n").unwrap();
    for id in ["e1", "e2"] {
        write_card(root, id);
    }
    let agent = root.join("bin/agent");
    fs::write(&agent, "#!/bin/sh\ncat > /dev/null\n").unwrap();
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.agents.binaries.claude = agent;
    (folder, workspace)
}

fn write_card(root: &Path, id: &str) {
    let playbook = format!(
        "id = \"{id}\"\ntitle = \"{id}\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n"
    );
    fs::write(root.join(format!(".rlab/generated/{id}.toml")), playbook).unwrap();
    let card = format!(
        "---\nid: {id}\nkind: experiment\ntitle: {id}\nplaybook: {id}\nstep: work\nstatus: implement\n---\n"
    );
    fs::write(root.join(format!(".rlab/cards/{id}.md")), card).unwrap();
}

#[cfg(unix)]
#[test]
fn stop_all_counts_running_and_queued_agents() {
    let (_folder, mut workspace) = one_slot_workspace();
    workspace.command("e1", AgentCommand::Start);
    workspace.command("e2", AgentCommand::Start);
    assert!(workspace.agents.is_queued("e2"));
    assert_eq!(workspace.active_agents(), 2);
    assert_eq!(workspace.stop_all_agents(), 2);
    assert_eq!(workspace.active_agents(), 0);
}

#[cfg(unix)]
#[test]
fn an_agent_waiting_for_a_slot_does_not_start_after_stop_all() {
    let (_folder, mut workspace) = one_slot_workspace();
    workspace.command("e1", AgentCommand::Start);
    workspace.command("e2", AgentCommand::Start);
    workspace.stop_all_agents();
    workspace.tick();
    workspace.tick();
    assert!(!workspace.agents.is_queued("e2"));
    assert!(
        !workspace
            .agents
            .live
            .get("e2")
            .is_some_and(|live| live.running()),
        "the queued agent started once the stop freed its slot"
    );
    assert!(workspace.agents.held.contains("e2"));
    assert_eq!(workspace.error, None);
}

#[test]
fn a_discarded_plan_is_not_selected_again_nor_chatted_with() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    rlab_core::project::scaffold::init(root, None).unwrap();
    let planner = rlab_core::project::plan::start_planning(root, "Reproduce LPL").unwrap();
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    assert_eq!(
        workspace.selection.card.as_deref(),
        Some(planner.meta.id.as_str())
    );

    workspace.discard_plan(&planner.meta.id);

    assert_eq!(workspace.error, None);
    assert_eq!(workspace.selection.card, None);
    assert!(workspace.view.is_none());
    assert_eq!(workspace.chat_target(), LEAD_ID);
}

#[test]
fn a_selected_discarded_plan_hands_the_chat_back_to_the_lead() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    rlab_core::project::scaffold::init(root, None).unwrap();
    let planner = rlab_core::project::plan::start_planning(root, "Reproduce LPL").unwrap();
    rlab_core::project::plan::discard_planner(root, &planner.meta.id).unwrap();
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.select_card(&planner.meta.id);
    assert_eq!(workspace.chat_target(), LEAD_ID);
}
