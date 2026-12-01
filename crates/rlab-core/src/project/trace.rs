//! Traces: an append-only log per card, `.rlab/traces/<card>.jsonl`, recording every
//! step change, agent message, tool call, file produced, gate result, verdict and answer.
//! Traces are committed with the project so any result can be traced back to how it
//! was produced.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceEvent {
    /// Milliseconds since the Unix epoch.
    pub ts_ms: u64,
    pub card: String,
    pub step: String,
    #[serde(flatten)]
    pub kind: TraceKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Agent,
    Checker,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum TraceKind {
    StepEntered,
    StepDone,
    /// A chat message. `uuid` points at the message in the agent session transcript.
    Message {
        session: String,
        uuid: String,
        role: Role,
        summary: String,
        /// Full message text (Markdown) when saved; older traces only have `summary`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    ToolCall {
        session: String,
        uuid: String,
        /// Tool call id from the agent backend, used to pair with [`TraceKind::ToolResult`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        tool: String,
        summary: String,
    },
    /// The outcome of a tool call, recorded so rejections and outputs stay readable after reload.
    ToolResult {
        tool_use_id: String,
        output: String,
        is_error: bool,
    },
    /// Token usage recorded for one agent turn on this step.
    Tokens {
        input: u64,
        output: u64,
        #[serde(default)]
        cache_read: u64,
        #[serde(default)]
        cache_write: u64,
        #[serde(default)]
        cost_usd: f64,
    },
    FileProduced {
        path: String,
        sha256: String,
    },
    Gate {
        gate: String,
        passed: bool,
        #[serde(default)]
        reasons: Vec<String>,
    },
    Verdict {
        number: u32,
        passed: bool,
        summary: String,
    },
    Question {
        text: String,
        #[serde(default)]
        answer: Option<String>,
    },
    RunStarted {
        run: String,
        target: String,
    },
    RunFinished {
        run: String,
        exit_code: i32,
    },
    /// The agent's own estimate of the minutes left on its substep.
    Estimate {
        minutes_left: u32,
        #[serde(default)]
        note: String,
    },
}

impl TraceEvent {
    pub fn now(card: &str, step: &str, kind: TraceKind) -> TraceEvent {
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as u64)
            .unwrap_or_default();
        TraceEvent {
            ts_ms,
            card: card.to_string(),
            step: step.to_string(),
            kind,
        }
    }

    /// One short line for timelines and tooltips.
    pub fn label(&self) -> String {
        match &self.kind {
            TraceKind::StepEntered => format!("entered {}", self.step),
            TraceKind::StepDone => format!("finished {}", self.step),
            TraceKind::Message { role, summary, .. } => format!("{role:?}: {summary}"),
            TraceKind::ToolCall { tool, summary, .. } => format!("{tool} {summary}"),
            TraceKind::ToolResult { is_error, .. } => {
                if *is_error {
                    "tool failed".to_string()
                } else {
                    "tool finished".to_string()
                }
            }
            TraceKind::Tokens {
                input,
                output,
                cache_read,
                cache_write,
                ..
            } => format!("{} tokens", input + output + cache_read + cache_write),
            TraceKind::FileProduced { path, .. } => format!("wrote {path}"),
            TraceKind::Gate { gate, passed, .. } => format!("{gate} {}", pass_word(*passed)),
            TraceKind::Verdict { number, passed, .. } => {
                format!("checker #{number} {}", pass_word(*passed))
            }
            TraceKind::Question { text, .. } => format!("asked: {text}"),
            TraceKind::RunStarted { run, target } => format!("run {run} started on {target}"),
            TraceKind::RunFinished { run, exit_code } => format!("run {run} exited {exit_code}"),
            TraceKind::Estimate { minutes_left, .. } => {
                format!("estimates {minutes_left} min left")
            }
        }
    }
}

fn pass_word(passed: bool) -> &'static str {
    if passed { "passed" } else { "failed" }
}

/// Append one event as a single JSON line.
pub fn append(path: &Path, event: &TraceEvent) -> Result<()> {
    if let Some(parent) = path.parent() {
        crate::util::fs::create_dir_all(parent)?;
    }
    let mut line =
        serde_json::to_string(event).map_err(|source| Error::Trace { line: 0, source })?;
    line.push('\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(Error::io(path))?;
    file.write_all(line.as_bytes()).map_err(Error::io(path))
}

/// Read a whole trace. A missing file is an empty trace.
pub fn read(path: &Path) -> Result<Vec<TraceEvent>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(Error::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line).map_err(|source| Error::Trace {
                line: index + 1,
                source,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appended_events_read_back_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("traces/e0001.jsonl");
        let first = TraceEvent::now("e0001", "config", TraceKind::StepEntered);
        let second = TraceEvent::now(
            "e0001",
            "prereg",
            TraceKind::Gate {
                gate: "G1".into(),
                passed: false,
                reasons: vec!["seed missing".into()],
            },
        );
        append(&path, &first).unwrap();
        append(&path, &second).unwrap();
        assert_eq!(read(&path).unwrap(), vec![first, second]);
    }

    #[test]
    fn missing_trace_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(&dir.path().join("none.jsonl")).unwrap().is_empty());
    }

    #[test]
    fn corrupt_line_reports_its_number() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        std::fs::write(&path, "{\"bad\": 1}\n").unwrap();
        assert!(matches!(read(&path), Err(Error::Trace { line: 1, .. })));
    }
}
