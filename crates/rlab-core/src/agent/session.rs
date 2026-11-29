//! One running agent: a `claude` process in stream-json mode, attached to one card.
//! A reader thread turns its stdout into [`AgentEvent`]s on a channel.

use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::protocol::{self, AgentEvent};

pub use super::tools::{ASK_USER_TOOL, STUDIO_TOOLS};

/// Assay's own tools never need the researcher's approval. `ask_user` is not here: its
/// ask rule is how the question reaches the studio.
const RLAB_TOOLS: [&str; 10] = [
    "mcp__rlab__complete_step",
    "mcp__rlab__update_eta",
    "mcp__rlab__report_blocked",
    "mcp__rlab__propose_flow",
    "mcp__rlab__submit_revision",
    "mcp__rlab__propose_revision",
    "mcp__rlab__record_decision",
    "mcp__rlab__workflow_status",
    "mcp__rlab__substep_details",
    "mcp__rlab__commit_and_push",
];
use crate::skills::SessionSkills;
use crate::types::{AgentBackend, Billing, Effort, Model, PermissionMode};

use super::agy::AgySession;
use super::codex::CodexSession;

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub agent_backend: AgentBackend,
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub agy: PathBuf,
    pub codex_model: Option<String>,
    pub agy_model: Option<String>,
    pub codex_thread_id: Option<String>,
    pub agy_session_id: Option<String>,
    pub rlab: PathBuf,
    pub project: PathBuf,
    pub card_id: String,
    pub session_id: String,
    pub resume: bool,
    pub model: Model,
    pub effort: Effort,
    pub permission_mode: PermissionMode,
    pub backend: Billing,
    pub mcp_servers: BTreeMap<String, Value>,
    pub system_prompt: String,
    /// The skills this agent's role gets (see [`crate::skills`]).
    pub skills: SessionSkills,
}

impl SessionConfig {
    /// The `claude` command line for this session.
    pub fn args(&self) -> Vec<String> {
        let mut args: Vec<String> = [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-prompt-tool",
            "stdio",
        ]
        .map(str::to_string)
        .to_vec();
        args.extend([
            "--permission-mode".to_string(),
            self.permission_mode.flag().to_string(),
        ]);
        let session_flag = if self.resume {
            "--resume"
        } else {
            "--session-id"
        };
        args.extend([session_flag.to_string(), self.session_id.clone()]);
        args.extend(["--mcp-config".to_string(), self.mcp_config().to_string()]);
        args.extend([
            "--agents".to_string(),
            super::subagents::definitions().to_string(),
        ]);
        let mut settings = json!({
            "permissions": { "ask": self.ask_rules(), "allow": RLAB_TOOLS },
            // Commits and pull requests are the researcher's alone: no AI co-author.
            "attribution": { "commit": "", "pr": "" },
            "includeCoAuthoredBy": false
        });
        args.extend([
            "--append-system-prompt".to_string(),
            self.system_prompt.clone(),
        ]);
        if let Some(model) = self.model.flag() {
            args.extend(["--model".to_string(), model.to_string()]);
        }
        if let Some(effort) = self.effort.flag() {
            args.extend(["--effort".to_string(), effort.to_string()]);
        }
        if let Billing::Api { key_command } = &self.backend {
            settings["apiKeyHelper"] = json!(key_command);
        }
        args.extend(self.skills.claude_args(&mut settings));
        args.extend(["--settings".to_string(), settings.to_string()]);
        args
    }

    /// Tool calls that always come to the researcher. `ask_user` must, in every mode, or
    /// its answer never arrives: Claude Code honours ask rules even when skipping all
    /// other prompts. Remote runs and budget extensions are approvals, so skipping
    /// prompts drops them.
    fn ask_rules(&self) -> Vec<&'static str> {
        let mut rules = vec![ASK_USER_TOOL];
        // The lead's actions on other agents run in the studio, reached through the same
        // prompt route as questions, so they work whatever the permission mode.
        rules.extend(STUDIO_TOOLS);
        if self.permission_mode != PermissionMode::BypassPermissions {
            rules.extend(["Bash(rlab run --target:*)", "Bash(Assay budget:*)"]);
        }
        rules
    }

    fn mcp_config(&self) -> Value {
        super::mcp::session_servers(&self.mcp_servers, &self.rlab, &self.project, &self.card_id)
    }
}

pub struct ClaudeSession {
    child: Child,
    stdin: ChildStdin,
    next_request: u64,
}

impl ClaudeSession {
    /// Start `claude`. `wake` is called after every event, e.g. to repaint the GUI.
    pub fn spawn(
        config: &SessionConfig,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<(Self, Receiver<AgentEvent>)> {
        let mut command = Command::new(&config.claude);
        command
            .args(config.args())
            .current_dir(&config.project)
            .env("RLAB_CARD", &config.card_id)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if config.backend == Billing::Subscription {
            command.env_remove("ANTHROPIC_API_KEY");
        }
        crate::util::ssh::share_connections(&mut command);
        end_with_parent(&mut command);
        let mut child = command.spawn()?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let (sender, events) = mpsc::channel();
        let stderr_tail = collect_stderr(stderr);
        std::thread::spawn(move || read_events(stdout, &sender, &stderr_tail, &wake));
        Ok((
            ClaudeSession {
                child,
                stdin,
                next_request: 0,
            },
            events,
        ))
    }

    pub fn send_user(&mut self, text: &str) -> std::io::Result<()> {
        self.write_line(&protocol::user_message(text))
    }

    pub fn allow(&mut self, request_id: &str, updated_input: &Value) -> std::io::Result<()> {
        self.write_line(&protocol::allow(request_id, updated_input))
    }

    pub fn deny(&mut self, request_id: &str, message: &str) -> std::io::Result<()> {
        self.write_line(&protocol::deny(request_id, message))
    }

    pub fn decline(&mut self, request_id: &str, subtype: &str) -> std::io::Result<()> {
        self.write_line(&protocol::decline(request_id, subtype))
    }

    pub fn interrupt(&mut self) -> std::io::Result<()> {
        self.control(json!({ "subtype": "interrupt" }))
    }

    pub fn set_model(&mut self, model: &str) -> std::io::Result<()> {
        self.control(json!({ "subtype": "set_model", "model": model }))
    }

    fn control(&mut self, request: Value) -> std::io::Result<()> {
        self.next_request += 1;
        let id = format!("rlab-{}", self.next_request);
        self.write_line(&protocol::control(&id, request))
    }

    fn write_line(&mut self, line: &str) -> std::io::Result<()> {
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()
    }
}

impl Drop for ClaudeSession {
    fn drop(&mut self) {
        // Ending the session must not leave a claude process behind.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

enum SessionKind {
    Claude(ClaudeSession),
    Codex(CodexSession),
    Agy(AgySession),
}

/// One running agent session on Claude Code, Codex, or Antigravity (AGY).
pub struct AgentSession {
    inner: SessionKind,
    pub events: Receiver<AgentEvent>,
}

impl AgentSession {
    pub fn spawn(
        config: &SessionConfig,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        match config.agent_backend {
            AgentBackend::Claude => {
                let (session, events) = ClaudeSession::spawn(config, wake)?;
                Ok(AgentSession {
                    inner: SessionKind::Claude(session),
                    events,
                })
            }
            AgentBackend::Codex => {
                let (session, events) = CodexSession::spawn(config, wake)?;
                Ok(AgentSession {
                    inner: SessionKind::Codex(session),
                    events,
                })
            }
            AgentBackend::Agy => {
                let (session, events) = AgySession::spawn(config, wake)?;
                Ok(AgentSession {
                    inner: SessionKind::Agy(session),
                    events,
                })
            }
        }
    }

    pub fn send_user(&mut self, text: &str) -> std::io::Result<()> {
        match &mut self.inner {
            SessionKind::Claude(s) => s.send_user(text),
            SessionKind::Codex(s) => s.send_user(text),
            SessionKind::Agy(s) => s.send_user(text),
        }
    }

    pub fn allow(&mut self, request_id: &str, updated_input: &Value) -> std::io::Result<()> {
        match &mut self.inner {
            SessionKind::Claude(s) => s.allow(request_id, updated_input),
            SessionKind::Codex(s) => s.allow(request_id, updated_input),
            SessionKind::Agy(s) => s.allow(request_id, updated_input),
        }
    }

    pub fn deny(&mut self, request_id: &str, message: &str) -> std::io::Result<()> {
        match &mut self.inner {
            SessionKind::Claude(s) => s.deny(request_id, message),
            SessionKind::Codex(s) => s.deny(request_id, message),
            SessionKind::Agy(s) => s.deny(request_id, message),
        }
    }

    pub fn decline(&mut self, request_id: &str, subtype: &str) -> std::io::Result<()> {
        match &mut self.inner {
            SessionKind::Claude(s) => s.decline(request_id, subtype),
            SessionKind::Codex(s) => s.decline(request_id, subtype),
            SessionKind::Agy(s) => s.decline(request_id, subtype),
        }
    }

    pub fn interrupt(&mut self) -> std::io::Result<()> {
        match &mut self.inner {
            SessionKind::Claude(s) => s.interrupt(),
            SessionKind::Codex(s) => s.interrupt(),
            SessionKind::Agy(s) => s.interrupt(),
        }
    }

    pub fn set_model(&mut self, model: &str) -> std::io::Result<()> {
        match &mut self.inner {
            SessionKind::Claude(s) => s.set_model(model),
            SessionKind::Codex(s) => s.set_model(model),
            SessionKind::Agy(s) => s.set_model(model),
        }
    }
}

/// Ask Linux to send the agent SIGTERM if the studio dies, so a crashed or killed studio
/// never leaves agent processes behind.
#[cfg(target_os = "linux")]
pub(super) fn end_with_parent(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: the closure runs in the forked child before exec and only calls prctl,
    // which is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// Other systems have no parent-death signal; `Drop` still ends the agent whenever the
/// studio closes normally.
#[cfg(not(target_os = "linux"))]
pub(super) fn end_with_parent(_command: &mut Command) {}

/// The last lines the agent wrote on stderr, read on their own thread.
pub(super) struct Tail {
    lines: Arc<Mutex<VecDeque<String>>>,
    /// Signalled when stderr closes, i.e. the agent has written its last line.
    closed: Receiver<()>,
}

impl Tail {
    /// The tail once stderr has closed. The process's exit closes stdout and stderr
    /// together, but the two readers race: without waiting, the exit could be reported
    /// before its error message (e.g. Claude's "No conversation found") is read. A
    /// child the agent left running may keep stderr open, so the wait is bounded.
    pub(super) fn text(&self) -> String {
        let _ = self.closed.recv_timeout(STDERR_GRACE);
        let lines = self.lines.lock().expect("stderr tail lock");
        lines.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

const STDERR_LINES: usize = 20;
/// How long to wait for the rest of stderr after stdout closes.
const STDERR_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

pub(super) fn collect_stderr(stderr: std::process::ChildStderr) -> Tail {
    let lines: Arc<Mutex<VecDeque<String>>> = Arc::default();
    let writer = Arc::clone(&lines);
    let (closed_tx, closed) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let mut lines = writer.lock().expect("stderr tail lock");
            if lines.len() == STDERR_LINES {
                lines.pop_front();
            }
            lines.push_back(line);
        }
        // The reader may already have given up waiting; nobody to tell then.
        let _ = closed_tx.send(());
    });
    Tail { lines, closed }
}

fn read_events(
    stdout: std::process::ChildStdout,
    sender: &Sender<AgentEvent>,
    stderr_tail: &Tail,
    wake: &dyn Fn(),
) {
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        // A line Assay cannot parse is skipped: the CLI adds message types over time.
        let Ok(events) = protocol::parse_line(&line) else {
            continue;
        };
        for event in events {
            if sender.send(event).is_err() {
                return;
            }
        }
        wake();
    }
    let stderr_tail = stderr_tail.text();
    let _ = sender.send(AgentEvent::Exited {
        code: None,
        stderr_tail,
    });
    wake();
}

#[cfg(test)]
mod tests;
