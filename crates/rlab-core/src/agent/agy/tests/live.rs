//! Against the real `agy acp` and `rlab mcp`. Ignored by default: they need an AGY
//! login, spend a little quota and take a minute. Build `rlab` first, then run
//! `cargo test -p rlab-core agy::tests::live -- --ignored`.

use serde_json::json;

use super::*;

fn live_config(project: &std::path::Path) -> SessionConfig {
    let rlab = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/rlab");
    assert!(rlab.exists(), "build Assay first: {}", rlab.display());
    let mut config = config(
        project.to_path_buf(),
        PathBuf::from("agy"),
        None,
        Some("gemini-3.8-flash-low"),
    );
    config.rlab = rlab;
    config
}

/// Run one turn, answering every question with "green", and return the agent's text.
fn ask_and_answer(prompt: &str) -> (Vec<String>, String) {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, events) = AgySession::spawn(&live_config(dir.path()), || {}).unwrap();
    session.send_user(prompt).unwrap();
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut asked = Vec::new();
    let mut text = String::new();
    while Instant::now() < deadline {
        match events.recv_timeout(Duration::from_millis(200)) {
            Ok(AgentEvent::Permission(request)) => {
                asked.push(request.tool_name.clone());
                let mut input = request.input.clone();
                input["answer"] = json!("green");
                session.allow(&request.request_id, &input).unwrap();
            }
            Ok(AgentEvent::Text { text: said, .. }) => text.push_str(&said),
            Ok(AgentEvent::TurnDone {
                is_error,
                text: why,
                ..
            }) => {
                assert!(!is_error, "{why}");
                return (asked, text);
            }
            Ok(AgentEvent::Exited { stderr_tail, .. }) => panic!("agy exited: {stderr_tail}"),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    panic!("no answer in time; asked {asked:?}, said {text:?}");
}

#[test]
#[ignore = "needs a logged-in agy and a built rlab"]
fn live_ask_user_reaches_the_studio_through_the_bridge() {
    let (asked, text) = ask_and_answer(
        "Call the mcp_rlab_ask_user tool with question 'Red or blue?'. \
         Then reply with only the colour the researcher chose.",
    );
    assert_eq!(asked, vec![ASK_USER_TOOL.to_string()]);
    assert!(text.to_lowercase().contains("green"), "{text}");
}

#[test]
#[ignore = "needs a logged-in agy and a built rlab"]
fn live_agy_ask_question_reaches_the_studio_as_a_form() {
    let (asked, text) = ask_and_answer(
        "Use your built-in ask_question tool to ask me: Red or blue? \
         Then reply with only my answer.",
    );
    assert_eq!(asked, vec![ASK_USER_TOOL.to_string()]);
    assert!(text.to_lowercase().contains("green"), "{text}");
}

#[test]
#[ignore = "needs a logged-in agy and a built rlab"]
fn live_missing_saved_conversation_starts_a_new_one_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = live_config(dir.path());
    let missing = "00000000-0000-0000-0000-000000000000";
    config.agy_session_id = Some(missing.to_string());
    let (session, events) = AgySession::spawn(&config, || {}).unwrap();
    let fake = Fake {
        _dir: dir,
        session,
        events,
    };
    let events = fake.until(|e| matches!(e, AgentEvent::Init { .. }));
    let new_id = init_session_id(&events).unwrap();
    assert_ne!(new_id, missing);
    assert!(
        notices(&events)
            .iter()
            .any(|(text, error)| *error && text.contains(missing))
    );
}
