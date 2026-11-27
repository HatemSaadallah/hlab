//! One running Codex agent (`codex app-server`), attached to one card or the lead.
//! A reader thread feeds Codex's messages to the [`CodexState`] and forwards the
//! resulting [`AgentEvent`]s; a writer thread owns stdin, so no lock is ever held while
//! writing to the pipe.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;

use super::requests::codex_args;
use super::server_requests::Resolution;
use super::state::CodexState;
use crate::agent::protocol::AgentEvent;
use crate::agent::session::{SessionConfig, Tail, collect_stderr, end_with_parent};

/// `wake` shared by the reader and writer threads.
type Wake = Arc<Mutex<Box<dyn Fn() + Send>>>;

pub struct CodexSession {
    child: Child,
    state: Arc<Mutex<CodexState>>,
}

impl CodexSession {
    /// Start `codex app-server` and return the session alongside its event receiver.
    /// `wake` is called after events arrive, e.g. to repaint the GUI.
    pub fn spawn(
        config: &SessionConfig,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<(Self, Receiver<AgentEvent>)> {
        let mut child = app_server_command(config).spawn()?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr_tail = collect_stderr(child.stderr.take().expect("stderr is piped"));
        let wake: Wake = Arc::new(Mutex::new(Box::new(wake)));
        let (sender, events) = mpsc::channel();
        let (line_sender, lines) = mpsc::channel();

        let mut initial = CodexState::new(config, line_sender);
        initial.begin()?;
        let state = Arc::new(Mutex::new(initial));
        let writer_events = sender.clone();
        let writer_wake = Arc::clone(&wake);
        std::thread::spawn(move || write_lines(stdin, &lines, &writer_events, &writer_wake));
        let reader_state = Arc::clone(&state);
        std::thread::spawn(move || {
            read_events(stdout, &reader_state, &sender, &stderr_tail, &wake)
        });
        Ok((CodexSession { child, state }, events))
    }

    pub fn send_user(&mut self, text: &str) -> std::io::Result<()> {
        self.state().send_user(text.to_string())
    }

    pub fn allow(&mut self, request_id: &str, updated_input: &Value) -> std::io::Result<()> {
        self.state()
            .resolve(request_id, Resolution::Allow(updated_input))
    }

    pub fn deny(&mut self, request_id: &str, message: &str) -> std::io::Result<()> {
        self.state().resolve(request_id, Resolution::Deny(message))
    }

    pub fn decline(&mut self, request_id: &str, subtype: &str) -> std::io::Result<()> {
        self.state()
            .resolve(request_id, Resolution::Decline(subtype))
    }

    pub fn interrupt(&mut self) -> std::io::Result<()> {
        self.state().interrupt()
    }

    pub fn set_model(&mut self, model: &str) -> std::io::Result<()> {
        self.state().set_model(model);
        Ok(())
    }

    fn state(&self) -> MutexGuard<'_, CodexState> {
        self.state.lock().expect("codex state lock")
    }
}

impl Drop for CodexSession {
    fn drop(&mut self) {
        // Ending the session must not leave a codex process behind.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn app_server_command(config: &SessionConfig) -> Command {
    let mut command = Command::new(&config.codex);
    command
        .args(codex_args(config))
        .current_dir(&config.project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    end_with_parent(&mut command);
    command
}

/// Write each queued line to Codex. A failed write is reported once and ends the
/// thread, after which sends fail and the studio hears about it from its own calls.
fn write_lines(
    mut stdin: ChildStdin,
    lines: &Receiver<String>,
    events: &Sender<AgentEvent>,
    wake: &Wake,
) {
    for line in lines {
        if let Err(err) = write_line(&mut stdin, &line) {
            let notice = AgentEvent::Notice {
                text: format!("Could not send to Codex: {err}"),
                error: true,
            };
            let _ = events.send(notice);
            call(wake);
            return;
        }
    }
}

fn write_line(stdin: &mut ChildStdin, line: &str) -> std::io::Result<()> {
    stdin.write_all(line.as_bytes())?;
    stdin.write_all(b"\n")?;
    stdin.flush()
}

fn read_events(
    stdout: ChildStdout,
    state: &Mutex<CodexState>,
    sender: &Sender<AgentEvent>,
    stderr_tail: &Tail,
    wake: &Wake,
) {
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        // A line rlab cannot parse is skipped: Codex adds message kinds over time.
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let events = state
            .lock()
            .expect("codex state lock")
            .handle_message(&message);
        if events.is_empty() {
            continue;
        }
        for event in events {
            if sender.send(event).is_err() {
                return;
            }
        }
        call(wake);
    }
    let stderr_tail = stderr_tail
        .lock()
        .expect("stderr tail lock")
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    let _ = sender.send(AgentEvent::Exited {
        code: None,
        stderr_tail,
    });
    call(wake);
}

fn call(wake: &Wake) {
    let wake = wake.lock().expect("wake lock");
    wake();
}
