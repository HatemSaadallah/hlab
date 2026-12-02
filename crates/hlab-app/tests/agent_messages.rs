//! The researcher's messages, answers and the activity list, against a temp project whose
//! agents are a stand-in program that accepts messages and never answers.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use hlab_app::agents::live::{AgentBinaries, ChatItem};
use hlab_app::agents::{AgentCommand, LEAD_ID};
use hlab_app::workspace::Workspace;
use hlab_app::workspace::activity::{Activity, AgentPlace};
use hlab_app::workspace::messaging::{SETTLED_NOTE, shown_text};
use hlab_core::agent::PermissionRequest;
use hlab_core::agent::session::ASK_USER_TOOL;
use serde_json::json;

struct Fixture {
    _dir: tempfile::TempDir,
    workspace: Workspace,
}

fn write_card(root: &Path, id: &str, status: &str) {
    let playbook = format!(
        "id = \"{id}\"\ntitle = \"{id}\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n"
    );
    fs::write(root.join(format!(".hlab/generated/{id}.toml")), playbook).unwrap();
    let card = format!(
        "---\nid: {id}\nkind: experiment\ntitle: Title of {id}\nplaybook: {id}\nstep: work\nstatus: {status}\n---\n"
    );
    fs::write(root.join(format!(".hlab/cards/{id}.md")), card).unwrap();
}

fn fixture(cards: &[(&str, &str)]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in [".hlab/cards", ".hlab/generated", "research", "bin"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    fs::write(root.join(".hlab/hlab.toml"), "[agents]\nmax_sessions = 4\n").unwrap();
    for (id, status) in cards {
        write_card(root, id, status);
    }
    let agent = root.join("bin/agent");
    // The shell keeps stdout open while `cat` swallows every message.
    fs::write(&agent, "#!/bin/sh\ncat > /dev/null\n").unwrap();
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.agents.binaries = AgentBinaries {
        claude: agent.clone(),
        codex: agent.clone(),
        agy: agent,
        skill_homes: Default::default(),
    };
    Fixture {
        _dir: dir,
        workspace,
    }
}

fn user_messages(workspace: &Workspace, card: &str) -> Vec<String> {
    workspace.agents.live[card]
        .chat
        .iter()
        .filter_map(|item| match item {
            ChatItem::User(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn ask(request_id: &str, question: &str) -> PermissionRequest {
    PermissionRequest {
        request_id: request_id.to_string(),
        tool_name: ASK_USER_TOOL.to_string(),
        display_name: "Ask".to_string(),
        input: json!({ "question": question, "options": [{ "label": "Yes" }] }),
    }
}

#[test]
fn a_message_starts_a_stopped_agent_and_reaches_a_running_one() {
    let mut fx = fixture(&[("e1", "implement")]);
    fx.workspace.message("e1", "Use three seeds.".to_string());
    assert!(fx.workspace.agent_running("e1"));
    fx.workspace.agents.live.get_mut("e1").unwrap().busy_since = None;

    fx.workspace.message("e1", "And log the loss.".to_string());

    assert_eq!(
        user_messages(&fx.workspace, "e1"),
        ["Use three seeds.", "And log the loss."]
    );
}

#[test]
fn a_note_to_a_done_substep_tells_its_agent_to_leave_the_files_alone() {
    let mut fx = fixture(&[("e1", "done")]);
    assert!(fx.workspace.note_to_substep("e1", "Why three seeds?", &[]));

    let sent = &user_messages(&fx.workspace, "e1")[0];
    assert!(sent.ends_with(SETTLED_NOTE));
    assert_eq!(shown_text(sent), "Why three seeds?");
}

#[test]
fn an_empty_note_sends_nothing() {
    let mut fx = fixture(&[("e1", "implement")]);
    assert!(!fx.workspace.note_to_substep("e1", "   ", &[]));
    assert!(!fx.workspace.agents.live.contains_key("e1"));
}

#[test]
fn the_composer_answers_a_waiting_question_but_not_a_permission_request() {
    let mut fx = fixture(&[("e1", "implement")]);
    fx.workspace.command("e1", AgentCommand::Start);
    let live = fx.workspace.agents.live.get_mut("e1").unwrap();
    let mut permission = ask("p1", "");
    permission.tool_name = "Bash".to_string();
    live.pending.push_back(permission);

    assert!(!fx.workspace.submit_chat("e1", "yes", &[]));
    assert_eq!(fx.workspace.agents.live["e1"].pending.len(), 1);

    let live = fx.workspace.agents.live.get_mut("e1").unwrap();
    live.pending.clear();
    live.pending.push_back(ask("q1", "Stratify the split?"));
    assert!(fx.workspace.submit_chat("e1", "Yes, by class", &[]));

    let live = &fx.workspace.agents.live["e1"];
    assert!(live.pending.is_empty());
    assert!(live.chat.iter().any(|item| matches!(
        item,
        ChatItem::Question { answer, .. } if answer == "Yes, by class"
    )));
}

#[test]
fn an_answer_to_a_question_already_answered_is_refused() {
    let mut fx = fixture(&[("e1", "implement")]);
    fx.workspace.command("e1", AgentCommand::Start);
    let live = fx.workspace.agents.live.get_mut("e1").unwrap();
    live.pending.push_back(ask("q2", "Second?"));

    let answered = fx.workspace.answer_question("e1", "q1", "Yes".to_string());

    assert!(answered.is_err());
    assert_eq!(fx.workspace.agents.live["e1"].pending.len(), 1);
}

#[test]
fn waiting_questions_list_each_asking_session_once_by_card() {
    let mut fx = fixture(&[("e1", "implement"), ("e2", "implement")]);
    for card in ["e2", "e1"] {
        fx.workspace.command(card, AgentCommand::Start);
    }
    fx.workspace
        .agents
        .live
        .get_mut("e2")
        .unwrap()
        .pending
        .extend([ask("a", "First?"), ask("b", "Second?")]);
    fx.workspace
        .agents
        .live
        .get_mut("e1")
        .unwrap()
        .pending
        .push_back(ask("c", "Other?"));

    let waiting = fx.workspace.agents.waiting_questions();

    let ids: Vec<&str> = waiting.iter().map(|q| q.request_id.as_str()).collect();
    assert_eq!(ids, ["c", "a"]);
}

#[test]
fn the_activity_list_puts_agents_that_need_you_first_and_the_queue_last() {
    let mut fx = fixture(&[
        ("e1", "implement"),
        ("e2", "implement"),
        ("e3", "implement"),
    ]);
    for card in ["e1", "e2"] {
        fx.workspace.command(card, AgentCommand::Start);
    }
    fx.workspace.agents.live.get_mut("e1").unwrap().busy_since = Some(Instant::now());
    fx.workspace
        .agents
        .live
        .get_mut("e2")
        .unwrap()
        .pending
        .push_back(ask("q", "Which?"));
    fx.workspace.agents.queue.push_back("e3".to_string());

    let rows = fx.workspace.activity_rows();

    let agents: Vec<&str> = rows.iter().map(|row| row.agent.as_str()).collect();
    assert_eq!(agents, ["e2", "e1", "e3"]);
    assert_eq!(rows[0].activity, Activity::NeedsYou);
    assert!(matches!(rows[1].activity, Activity::Working { .. }));
    assert_eq!(rows[2].activity, Activity::Queued);
    assert_eq!(fx.workspace.agent_title("e3"), "Title of e3");
    assert_eq!(fx.workspace.agent_title(LEAD_ID), "The lead");
}

#[test]
fn the_project_chat_talks_to_the_lead_unless_a_planner_is_selected() {
    let mut fx = fixture(&[("e1", "implement")]);
    fx.workspace.select_card("e1");
    assert_eq!(fx.workspace.chat_target(), LEAD_ID);
}

fn write_planner(root: &Path, id: &str) {
    let playbook_id = hlab_core::project::plan::planning::planner_playbook_id(id);
    let playbook = format!(
        "id = \"{playbook_id}\"\ntitle = \"Plan\"\nsummary = \"\"\n[[steps]]\nid = \"plan\"\ntitle = \"Plan\"\nkind = \"work\"\nsummary = \"\"\n"
    );
    fs::write(
        root.join(format!(".hlab/generated/{playbook_id}.toml")),
        playbook,
    )
    .unwrap();
    let card = format!(
        "---\nid: {id}\nkind: experiment\ntitle: Planning\nplaybook: {playbook_id}\nstep: plan\nstatus: implement\n---\n"
    );
    fs::write(root.join(format!(".hlab/cards/{id}.md")), card).unwrap();
}

fn with_planner() -> Fixture {
    let mut fx = fixture(&[("e1", "implement")]);
    let root = fx.workspace.root.clone();
    write_planner(&root, "p1");
    fx.workspace.reload();
    fx
}

#[test]
fn going_to_the_lead_lets_go_of_a_selected_planner_so_the_chat_shows_the_lead() {
    let mut fx = with_planner();
    fx.workspace.select_card("p1");
    assert_eq!(fx.workspace.chat_target(), "p1");
    assert_eq!(fx.workspace.focus_agent(LEAD_ID), AgentPlace::Chat);
    assert_eq!(fx.workspace.chat_target(), LEAD_ID);
}

#[test]
fn going_to_the_lead_keeps_a_selected_substep() {
    let mut fx = fixture(&[("e1", "implement")]);
    fx.workspace.select_card("e1");
    assert_eq!(fx.workspace.focus_agent(LEAD_ID), AgentPlace::Chat);
    assert_eq!(fx.workspace.selection.card.as_deref(), Some("e1"));
}

#[test]
fn going_to_a_planner_opens_its_chat_and_a_substep_its_card() {
    let mut fx = with_planner();
    assert_eq!(fx.workspace.focus_agent("p1"), AgentPlace::ChatAndCard);
    assert_eq!(fx.workspace.chat_target(), "p1");
    assert_eq!(fx.workspace.focus_agent("e1"), AgentPlace::Card);
    assert_eq!(fx.workspace.selection.card.as_deref(), Some("e1"));
}
