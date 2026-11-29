//! Session slots, backend switches and the usage-limit fallback, with a stand-in agent
//! program that accepts messages and never answers.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use rlab_core::agent::{LimitStatus, Usage, registry};
use rlab_core::project::Project;
use rlab_core::types::AgentBackend;

use super::backends::BackendState;
use super::live::{AgentBinaries, ChatItem};
use super::state::AgentState;
use super::{AgentCommand, AgentContext, Agents, FirstPrompt};
use crate::Waker;

struct Fixture {
    dir: tempfile::TempDir,
    waker: Waker,
    agents: Agents,
}

impl Fixture {
    /// A project whose cards have the given statuses, and `max_sessions` slots.
    fn new(cards: &[(&str, &str)], max_sessions: usize) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in [".rlab/cards", ".rlab/generated", "research", "bin"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let config = format!("[agents]\nmax_sessions = {max_sessions}\n");
        std::fs::write(root.join(".rlab/rlab.toml"), config).unwrap();
        for (id, status) in cards {
            write_card(root, id, status);
        }
        let agent = root.join("bin/agent");
        // The shell keeps stdout open (an exec'd `cat` would close it and look like an
        // exit) while `cat` swallows every message.
        std::fs::write(&agent, "#!/bin/sh\ncat > /dev/null\n").unwrap();
        std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();
        let agents = Agents {
            binaries: AgentBinaries {
                claude: agent.clone(),
                codex: agent.clone(),
                agy: agent,
                skill_homes: Default::default(),
            },
            ..Agents::default()
        };
        Fixture {
            dir,
            waker: Arc::new(|| {}),
            agents,
        }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

    fn apply(&mut self, card: &str, command: AgentCommand) -> Option<String> {
        let root = self.root();
        let project = Project::load(&root).unwrap();
        let ctx = AgentContext {
            root: &root,
            project: Some(&project),
            waker: &self.waker,
        };
        self.agents.apply(&ctx, card, command)
    }

    fn pump(&mut self) {
        let root = self.root();
        let project = Project::load(&root).unwrap();
        let ctx = AgentContext {
            root: &root,
            project: Some(&project),
            waker: &self.waker,
        };
        let (_, error) = self.agents.pump(&ctx);
        assert_eq!(error, None);
    }

    fn release_and_drain(&mut self) {
        let root = self.root();
        let project = Project::load(&root).unwrap();
        let ctx = AgentContext {
            root: &root,
            project: Some(&project),
            waker: &self.waker,
        };
        self.agents
            .release_inactive_slots(&project, &std::collections::HashSet::new());
        assert_eq!(self.agents.drain_queue(&ctx), None);
    }

    /// Start `card` and wait for nothing: the stand-in is between turns at once.
    fn start_between_turns(&mut self, card: &str) {
        assert_eq!(self.apply(card, AgentCommand::Start), None);
        self.live(card).busy_since = None;
    }

    fn live(&mut self, card: &str) -> &mut super::live::LiveSession {
        self.agents.live.get_mut(card).unwrap()
    }

    fn hit_limit(&mut self, card: &str, resets_at: u64) {
        let live = self.live(card);
        live.limit_hit = true;
        live.usage = Some(Usage {
            status: LimitStatus::Rejected,
            resets_at,
            five_hour: Some(1.0),
            seven_day: None,
        });
    }

    fn decision_log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("research/decision-log.md"))
            .unwrap_or_default()
    }
}

fn write_card(root: &Path, id: &str, status: &str) {
    let playbook = format!(
        "id = \"{id}\"\ntitle = \"{id}\"\nsummary = \"\"\n[[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"\"\n"
    );
    std::fs::write(root.join(format!(".rlab/generated/{id}.toml")), playbook).unwrap();
    let card = format!(
        "---\nid: {id}\nkind: experiment\ntitle: {id}\nplaybook: {id}\nstep: work\nstatus: {status}\n---\n"
    );
    std::fs::write(root.join(format!(".rlab/cards/{id}.md")), card).unwrap();
}

fn far_future() -> u64 {
    super::live::unix_now() + 3600
}

#[test]
fn switching_a_stopped_session_starts_nothing() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    fx.start_between_turns("e1");
    fx.apply("e1", AgentCommand::Stop);

    assert_eq!(
        fx.apply("e1", AgentCommand::SwitchBackend(AgentBackend::Codex)),
        None
    );

    assert!(!fx.live("e1").running());
    assert_eq!(fx.agents.running_count(), 0);
}

#[test]
fn switching_a_snoozed_session_neither_starts_it_nor_takes_a_slot() {
    let mut fx = Fixture::new(&[("e1", "implement"), ("e2", "implement")], 1);
    fx.start_between_turns("e1");
    fx.live("e1").snooze(far_future());
    fx.start_between_turns("e2");

    fx.apply("e1", AgentCommand::SwitchBackend(AgentBackend::Codex));

    assert!(!fx.live("e1").running());
    assert_eq!(fx.live("e1").snooze_until, None);
    assert_eq!(fx.agents.running_count(), 1);
}

#[test]
fn a_session_between_turns_switches_backend_at_once_and_logs_it() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    fx.start_between_turns("e1");

    assert_eq!(
        fx.apply("e1", AgentCommand::SwitchBackend(AgentBackend::Codex)),
        None
    );

    assert_eq!(fx.live("e1").backend(), AgentBackend::Codex);
    assert!(fx.live("e1").running());
    assert!(
        fx.decision_log()
            .contains("Moved this agent from Claude to Codex")
    );
}

#[test]
fn a_working_session_switches_backend_only_when_its_turn_ends() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    fx.start_between_turns("e1");
    fx.live("e1").busy_since = Some(Instant::now());

    fx.apply("e1", AgentCommand::SwitchBackend(AgentBackend::Codex));
    assert_eq!(fx.live("e1").backend(), AgentBackend::Claude);
    assert!(fx.live("e1").deferred.is_some());

    fx.live("e1").busy_since = None;
    fx.pump();
    assert_eq!(fx.live("e1").backend(), AgentBackend::Codex);
    assert!(fx.live("e1").deferred.is_none());
}

#[test]
fn a_backend_switch_keeps_within_the_session_limit() {
    let mut fx = Fixture::new(&[("e1", "implement"), ("e2", "implement")], 1);
    fx.start_between_turns("e1");
    fx.apply("e2", AgentCommand::Start);
    assert!(fx.agents.is_queued("e2"));

    fx.apply("e1", AgentCommand::SwitchBackend(AgentBackend::Agy));

    assert_eq!(fx.agents.running_count(), 1);
    assert!(fx.agents.is_queued("e2"));
}

#[test]
fn continuing_with_codex_also_moves_queued_cards_and_is_saved() {
    let mut fx = Fixture::new(&[("e1", "implement"), ("e2", "implement")], 1);
    fx.start_between_turns("e1");
    fx.apply("e2", AgentCommand::Start);
    fx.hit_limit("e1", far_future());

    assert_eq!(
        fx.apply("e1", AgentCommand::ContinueWith(AgentBackend::Codex)),
        None
    );
    assert_eq!(fx.live("e1").backend(), AgentBackend::Codex);

    fx.apply("e1", AgentCommand::Stop);
    fx.release_and_drain();
    assert_eq!(fx.live("e2").backend(), AgentBackend::Codex);
    let saved = BackendState::load(&fx.root()).unwrap();
    assert_eq!(saved.fallback.map(|f| f.to), Some(AgentBackend::Codex));
    assert!(
        fx.decision_log()
            .contains("Moved this agent from Claude to Codex")
    );
}

#[test]
fn an_expired_fallback_starts_new_agents_on_their_own_backend() {
    let mut fx = Fixture::new(&[("e1", "implement"), ("e2", "implement")], 2);
    fx.start_between_turns("e1");
    fx.hit_limit("e1", 1);
    fx.apply("e1", AgentCommand::ContinueWith(AgentBackend::Codex));
    fx.pump();

    fx.apply("e2", AgentCommand::Start);

    assert_eq!(fx.agents.backends.fallback, None);
    assert_eq!(fx.live("e2").backend(), AgentBackend::Claude);
}

#[test]
fn a_conversation_moved_to_codex_and_back_resumes_its_claude_session() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    fx.start_between_turns("e1");
    let claude_session = fx.live("e1").config.session_id.clone();
    // What Claude's start message does once it has begun the conversation.
    registry::save_claude_session(&fx.root(), "e1", &claude_session).unwrap();
    fx.apply("e1", AgentCommand::SwitchBackend(AgentBackend::Codex));
    registry::save_codex_thread(&fx.root(), "e1", "thread-1").unwrap();
    fx.live("e1").busy_since = None;

    fx.apply("e1", AgentCommand::SwitchBackend(AgentBackend::Claude));

    let config = &fx.live("e1").config;
    assert_eq!(config.session_id, claude_session);
    assert!(config.resume);
    assert_eq!(
        registry::codex_thread(&fx.root(), "e1").unwrap().as_deref(),
        Some("thread-1")
    );
}

#[test]
fn idle_agents_on_reviewed_cards_give_their_slots_to_the_queue() {
    let mut fx = Fixture::new(&[("e1", "implement"), ("e2", "implement")], 1);
    fx.start_between_turns("e1");
    fx.apply("e2", AgentCommand::Start);
    write_card(&fx.root(), "e1", "check");

    fx.release_and_drain();

    assert!(!fx.live("e1").running());
    assert!(fx.live("e2").running());
}

#[test]
fn an_agent_stopped_by_its_limit_on_a_done_card_frees_its_slot() {
    let mut fx = Fixture::new(&[("e1", "implement"), ("e2", "implement")], 1);
    fx.start_between_turns("e1");
    fx.apply("e2", AgentCommand::Start);
    fx.hit_limit("e1", far_future());
    write_card(&fx.root(), "e1", "done");

    fx.release_and_drain();

    assert!(fx.live("e2").running());
}

#[test]
fn a_message_for_a_busy_agent_waits_for_its_turn_to_end() {
    let mut fx = Fixture::new(&[("e1", "implement")], 1);
    fx.start_between_turns("e1");
    fx.live("e1").busy_since = Some(Instant::now());

    fx.apply("e1", AgentCommand::StartWith("Also plot the loss.".into()));
    assert_eq!(fx.live("e1").outbox.len(), 1);

    fx.live("e1").busy_since = None;
    fx.pump();
    let live = fx.live("e1");
    assert!(live.outbox.is_empty());
    let delivered = live
        .chat
        .iter()
        .any(|item| matches!(item, ChatItem::User(text) if text == "Also plot the loss."));
    assert!(delivered);
}

#[test]
fn a_new_claude_session_id_is_not_saved_before_claude_confirms_it() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    fx.start_between_turns("e1");
    assert!(!fx.live("e1").config.resume);
    assert_eq!(registry::claude_session(&fx.root(), "e1").unwrap(), None);
}

#[test]
fn a_saved_claude_conversation_that_does_not_exist_starts_again_fresh() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    let claude = fx.root().join("bin/claude");
    // Like Claude Code: refuse to resume an unknown conversation, otherwise wait.
    let script = "#!/bin/sh\ncase \"$*\" in *--resume*) \
        echo 'No conversation found with session ID: dead-id' >&2; exit 1;; esac\ncat > /dev/null\n";
    std::fs::write(&claude, script).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    fx.agents.binaries.claude = claude;
    registry::save_claude_session(&fx.root(), "e1", "dead-id").unwrap();

    assert_eq!(fx.apply("e1", AgentCommand::Start), None);
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    while fx.live("e1").config.resume && Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
        fx.pump();
    }

    let live = fx.live("e1");
    assert!(
        !live.config.resume,
        "never noticed the missing conversation"
    );
    assert!(live.running(), "did not start again");
    assert_ne!(live.config.session_id, "dead-id".to_string());
    assert_eq!(registry::claude_session(&fx.root(), "e1").unwrap(), None);
}

#[test]
fn a_stopped_substep_stays_stopped_until_someone_starts_it() {
    let mut fx = Fixture::new(&[("e1", "plan")], 2);
    fx.apply("e1", AgentCommand::Start);
    fx.pump();
    fx.apply("e1", AgentCommand::Stop);
    assert!(!fx.live("e1").running());
    // Assay's own follow-ups (check findings, a run that ended) do not wake it...
    let automatic = AgentCommand::StartAutomatic {
        message: "Checker failed the card.".into(),
        shown: "Checker failed the card.".into(),
    };
    assert_eq!(fx.apply("e1", automatic), None);
    assert!(!fx.live("e1").running());
    // ...and the hold outlives this run of rlab.
    assert!(super::held::Held::load(&fx.root()).unwrap().contains("e1"));
    // An explicit start does, and releases the hold.
    fx.apply("e1", AgentCommand::Start);
    assert!(fx.live("e1").running());
    assert!(!super::held::Held::load(&fx.root()).unwrap().contains("e1"));
}

#[test]
fn a_backend_limit_outlives_its_session_and_a_restart() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    fx.start_between_turns("e1");
    fx.hit_limit("e1", far_future());
    fx.pump();
    // The session that hit the limit is gone, and Assay starts again from its files.
    fx.agents.live.clear();
    let restarted = Agents {
        backends: BackendState::load(&fx.root()).unwrap(),
        ..Agents::default()
    };
    assert!(restarted.backend_at_limit(AgentBackend::Claude));
    assert!(!restarted.backend_at_limit(AgentBackend::Codex));
}

#[test]
fn stop_stops_even_when_the_hold_cannot_be_saved() {
    let mut fx = Fixture::new(&[("e1", "plan")], 2);
    fx.start_between_turns("e1");
    // A file where the state folder should be: the hold cannot be written.
    let state = rlab_core::project::layout::state_dir(&fx.root());
    let _ = std::fs::remove_dir_all(&state);
    std::fs::write(&state, "not a folder").unwrap();
    let error = fx.apply("e1", AgentCommand::Stop);
    assert!(error.is_some_and(|text| text.contains("on hold")));
    assert!(!fx.live("e1").running());
}

#[test]
fn an_older_allowed_report_does_not_erase_a_remembered_limit() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    fx.start_between_turns("e1");
    fx.agents
        .backends
        .limits
        .insert(AgentBackend::Claude, far_future());
    fx.live("e1").usage = Some(Usage {
        status: LimitStatus::Allowed,
        resets_at: 0,
        five_hour: Some(0.2),
        seven_day: None,
    });
    fx.pump();
    assert!(fx.agents.backend_at_limit(AgentBackend::Claude));
}

#[test]
fn a_limit_without_a_reset_time_is_not_pushed_back_each_tick() {
    let mut fx = Fixture::new(&[("e1", "implement")], 2);
    fx.start_between_turns("e1");
    fx.hit_limit("e1", 0);
    fx.pump();
    let first = fx.agents.backends.limits[&AgentBackend::Claude];
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fx.pump();
    assert_eq!(fx.agents.backends.limits[&AgentBackend::Claude], first);
}

#[test]
fn an_agent_waiting_on_its_runs_gives_its_slot_to_a_queued_one_and_comes_back_when_a_run_ends() {
    let mut fx = Fixture::new(&[("e1", "implement"), ("e2", "implement")], 1);
    fx.start_between_turns("e1");
    assert_eq!(fx.apply("e2", AgentCommand::Start), None);
    assert!(fx.agents.is_queued("e2"), "one slot: e2 waits");

    let root = fx.root();
    let project = Project::load(&root).unwrap();
    let runs_going: std::collections::HashSet<String> = ["e1".to_string()].into();
    assert_eq!(fx.agents.release_inactive_slots(&project, &runs_going), 1);
    assert!(!fx.live("e1").running());
    assert_eq!(
        fx.agents.state("e1"),
        AgentState::Idle,
        "parked agents read as idle"
    );

    fx.agents.run_finished("e1", "r3", 0);
    assert!(
        fx.agents.is_queued("e1"),
        "its run ended: it waits for a slot again"
    );
    let Some(FirstPrompt::Automatic { message, .. }) = fx.agents.first_prompts.get("e1") else {
        panic!("no message for e1 when it starts again");
    };
    assert!(
        message.contains("Run r3 finished with exit code 0."),
        "{message}"
    );
}

#[test]
fn an_agent_waiting_on_its_runs_keeps_its_slot_when_no_one_is_queued() {
    let mut fx = Fixture::new(&[("e1", "implement")], 1);
    fx.start_between_turns("e1");
    let root = fx.root();
    let project = Project::load(&root).unwrap();
    let runs_going: std::collections::HashSet<String> = ["e1".to_string()].into();
    assert_eq!(fx.agents.release_inactive_slots(&project, &runs_going), 0);
    assert!(fx.live("e1").running());
}

#[test]
fn a_claude_agent_switched_now_changes_model_mid_turn_without_a_restart() {
    let mut fx = Fixture::new(&[("e1", "implement")], 1);
    fx.start_between_turns("e1");
    fx.live("e1").busy_since = Some(Instant::now());
    assert_eq!(
        fx.apply(
            "e1",
            AgentCommand::SwitchModelNow(rlab_core::types::Model::Sonnet)
        ),
        None
    );
    let live = fx.live("e1");
    assert_eq!(live.requested_model.as_deref(), Some("sonnet"));
    assert_eq!(live.config.model, rlab_core::types::Model::Sonnet);
    assert!(
        live.deferred.is_none(),
        "no restart waits for the turn to end"
    );
}

#[test]
fn a_claude_agent_switched_after_its_turn_restarts_when_the_turn_ends() {
    let mut fx = Fixture::new(&[("e1", "implement")], 1);
    fx.start_between_turns("e1");
    fx.live("e1").busy_since = Some(Instant::now());
    assert_eq!(
        fx.apply(
            "e1",
            AgentCommand::SwitchModel(rlab_core::types::Model::Sonnet)
        ),
        None
    );
    assert!(fx.live("e1").deferred.is_some());
}

#[test]
fn an_answer_that_comes_after_the_turn_ended_reaches_the_agent_as_a_message() {
    let mut fx = Fixture::new(&[("e1", "implement")], 1);
    fx.start_between_turns("e1");
    let live = fx.live("e1");
    live.pending
        .push_back(rlab_core::agent::protocol::PermissionRequest {
            request_id: "q1".to_string(),
            tool_name: "ask_user".to_string(),
            display_name: "Ask the researcher".to_string(),
            input: serde_json::json!({ "question": "Which budget?" }),
        });
    live.leave_pending_open();
    let answer = AgentCommand::Resolve {
        allow: true,
        answer: Some("Keep the $45 cap".to_string()),
    };
    assert_eq!(fx.apply("e1", answer), None);
    let live = fx.live("e1");
    assert!(live.pending.is_empty());
    assert!(
        live.outbox.is_empty(),
        "sent at once: the agent is between turns"
    );
    let sent = live.chat.iter().any(|item| {
        matches!(item, ChatItem::Notice { text, .. } if text.contains("sent the answer as a new message"))
    });
    assert!(sent, "{:?}", live.chat);
    assert!(fx.decision_log().contains("Keep the $45 cap"));
}
