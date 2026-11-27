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

/// How the session is billed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backend {
    /// The user's Claude subscription. `ANTHROPIC_API_KEY` is removed so nothing is
    /// billed to the API by accident.
    Subscription,
    /// An API key printed by a command (Claude Code's `apiKeyHelper`), so the key itself
    /// never passes through rlab or lands in the project.
    Api { key_command: String },
}

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub claude: PathBuf,
    pub rlab: PathBuf,
    pub project: PathBuf,
    pub card_id: String,
    pub session_id: String,
    pub resume: bool,
    pub model: Option<String>,
    /// Claude Code `--effort` level; `None` uses Claude Code's default.
    pub effort: Option<String>,
    /// Claude Code permission mode (acceptEdits, default, plan).
    pub permission_mode: String,
    pub backend: Backend,
    pub mcp_servers: BTreeMap<String, Value>,
    pub system_prompt: String,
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
            self.permission_mode.clone(),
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
        // Remote runs and budget extensions always need the researcher, whatever the
        // user's own allow rules say.
        let mut settings = json!({
            "permissions": { "ask": ["Bash(rlab run --target:*)", "Bash(rlab budget:*)"] },
            // Commits and pull requests are the researcher's alone: no AI co-author.
            "attribution": { "commit": "", "pr": "" },
            "includeCoAuthoredBy": false
        });
        args.extend([
            "--append-system-prompt".to_string(),
            self.system_prompt.clone(),
        ]);
        if let Some(model) = &self.model {
            args.extend(["--model".to_string(), model.clone()]);
        }
        if let Some(effort) = &self.effort {
            args.extend(["--effort".to_string(), effort.clone()]);
        }
        if let Backend::Api { key_command } = &self.backend {
            settings["apiKeyHelper"] = json!(key_command);
        }
        args.extend(["--settings".to_string(), settings.to_string()]);
        args
    }

    fn mcp_config(&self) -> Value {
        let mut servers = self.mcp_servers.clone();
        servers.insert(
            "rlab".to_string(),
            json!({
                "command": self.rlab,
                "args": ["mcp"],
                "env": { "RLAB_PROJECT": self.project, "RLAB_CARD": self.card_id }
            }),
        );
        json!({ "mcpServers": servers })
    }
}

pub struct AgentSession {
    child: Child,
    stdin: ChildStdin,
    pub events: Receiver<AgentEvent>,
    next_request: u64,
}

impl AgentSession {
    /// Start `claude`. `wake` is called after every event, e.g. to repaint the GUI.
    pub fn spawn(
        config: &SessionConfig,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let mut command = Command::new(&config.claude);
        command
            .args(config.args())
            .current_dir(&config.project)
            .env("RLAB_CARD", &config.card_id)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if config.backend == Backend::Subscription {
            command.env_remove("ANTHROPIC_API_KEY");
        }
        end_with_parent(&mut command);
        let mut child = command.spawn()?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let (sender, events) = mpsc::channel();
        let stderr_tail = collect_stderr(stderr);
        std::thread::spawn(move || read_events(stdout, &sender, &stderr_tail, &wake));
        Ok(AgentSession {
            child,
            stdin,
            events,
            next_request: 0,
        })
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

impl Drop for AgentSession {
    fn drop(&mut self) {
        // Ending the session must not leave a claude process behind.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Ask Linux to send the agent SIGTERM if the studio dies, so a crashed or killed studio
/// never leaves `claude` processes behind.
fn end_with_parent(command: &mut Command) {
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

type Tail = Arc<Mutex<VecDeque<String>>>;

const STDERR_LINES: usize = 20;

fn collect_stderr(stderr: std::process::ChildStderr) -> Tail {
    let tail: Tail = Arc::default();
    let writer = Arc::clone(&tail);
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let mut lines = writer.lock().expect("stderr tail lock");
            if lines.len() == STDERR_LINES {
                lines.pop_front();
            }
            lines.push_back(line);
        }
    });
    tail
}

fn read_events(
    stdout: std::process::ChildStdout,
    sender: &Sender<AgentEvent>,
    stderr_tail: &Tail,
    wake: &dyn Fn(),
) {
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        // A line rlab cannot parse is skipped: the CLI adds message types over time.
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
    let tail = stderr_tail.lock().expect("stderr tail lock");
    let stderr_tail = tail.iter().cloned().collect::<Vec<_>>().join("\n");
    let _ = sender.send(AgentEvent::Exited {
        code: None,
        stderr_tail,
    });
    wake();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(backend: Backend, resume: bool) -> SessionConfig {
        SessionConfig {
            claude: "claude".into(),
            rlab: "/bin/rlab".into(),
            project: "/proj".into(),
            card_id: "e0001".into(),
            session_id: "abc".into(),
            resume,
            model: Some("sonnet".into()),
            effort: Some("high".into()),
            permission_mode: "acceptEdits".into(),
            backend,
            mcp_servers: BTreeMap::new(),
            system_prompt: "contract".into(),
        }
    }

    fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let index = args.iter().position(|arg| arg == flag)?;
        args.get(index + 1).map(String::as_str)
    }

    #[test]
    fn new_session_uses_its_id_and_routes_prompts_to_the_studio() {
        let args = config(Backend::Subscription, false).args();
        assert_eq!(flag_value(&args, "--session-id"), Some("abc"));
        assert_eq!(flag_value(&args, "--permission-prompt-tool"), Some("stdio"));
        assert_eq!(flag_value(&args, "--model"), Some("sonnet"));
        assert_eq!(flag_value(&args, "--effort"), Some("high"));
        assert_eq!(flag_value(&args, "--permission-mode"), Some("acceptEdits"));
        let settings: Value =
            serde_json::from_str(flag_value(&args, "--settings").unwrap()).unwrap();
        assert!(settings.get("apiKeyHelper").is_none());
        assert_eq!(
            settings["permissions"]["ask"][0],
            "Bash(rlab run --target:*)"
        );
    }

    #[test]
    fn resumed_session_uses_resume() {
        let args = config(Backend::Subscription, true).args();
        assert_eq!(flag_value(&args, "--resume"), Some("abc"));
        assert!(!args.contains(&"--session-id".to_string()));
    }

    #[test]
    fn custom_mcp_servers_are_merged_with_rlab() {
        let mut config = config(Backend::Subscription, false);
        config.mcp_servers.insert(
            "filesystem".to_string(),
            json!({ "command": "node", "args": ["server.js"] }),
        );

        let args = config.args();
        let mcp: Value = serde_json::from_str(flag_value(&args, "--mcp-config").unwrap()).unwrap();

        assert_eq!(mcp["mcpServers"]["filesystem"]["command"], "node");
        assert_eq!(mcp["mcpServers"]["rlab"]["env"]["RLAB_CARD"], "e0001");
    }

    #[test]
    fn api_backend_passes_the_key_helper_not_the_key() {
        let backend = Backend::Api {
            key_command: "secret-tool lookup service rlab".into(),
        };
        let args = config(backend, false).args();
        let settings: Value =
            serde_json::from_str(flag_value(&args, "--settings").unwrap()).unwrap();
        assert_eq!(settings["apiKeyHelper"], "secret-tool lookup service rlab");
    }

    #[test]
    fn mcp_server_knows_project_and_card() {
        let args = config(Backend::Subscription, false).args();
        let mcp: Value = serde_json::from_str(flag_value(&args, "--mcp-config").unwrap()).unwrap();
        assert_eq!(mcp["mcpServers"]["rlab"]["env"]["RLAB_CARD"], "e0001");
    }
}
