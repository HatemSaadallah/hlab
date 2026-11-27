//! Traces: an append-only log per card, `research/traces/<card>.jsonl`, recording every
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
    },
    ToolCall {
        session: String,
        uuid: String,
        tool: String,
        summary: String,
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
            TraceKind::FileProduced { path, .. } => format!("wrote {path}"),
            TraceKind::Gate { gate, passed, .. } => format!("{gate} {}", pass_word(*passed)),
            TraceKind::Verdict { number, passed, .. } => {
                format!("checker #{number} {}", pass_word(*passed))
            }
            TraceKind::Question { text, .. } => format!("asked: {text}"),
            TraceKind::RunStarted { run, target } => format!("run {run} started on {target}"),
            TraceKind::RunFinished { run, exit_code } => format!("run {run} exited {exit_code}"),
        }
    }
}

fn pass_word(passed: bool) -> &'static str {
    if passed { "passed" } else { "failed" }
}

/// Append one event as a single JSON line.
pub fn append(path: &Path, event: &TraceEvent) -> Result<()> {
    let io_error = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error)?;
    }
    let mut line =
        serde_json::to_string(event).map_err(|source| Error::Trace { line: 0, source })?;
    line.push('\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(io_error)?;
    file.write_all(line.as_bytes()).map_err(io_error)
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

/// Move a planning trace to its approved card id while preserving event order.
pub fn rekey(old_path: &Path, new_path: &Path, new_card_id: &str) -> Result<()> {
    if !old_path.exists() {
        return Ok(());
    }
    if new_path.exists() {
        return Err(crate::error::Error::Config(format!(
            "trace already exists for the approved card at {}",
            new_path.display()
        )));
    }
    let mut events = read(old_path)?;
    for event in &mut events {
        event.card = new_card_id.to_string();
    }
    let mut text = String::new();
    for event in &events {
        text.push_str(
            &serde_json::to_string(event)
                .map_err(|source| crate::error::Error::Trace { line: 0, source })?,
        );
        text.push('\n');
    }
    let parent = new_path.parent().expect("trace path has a parent");
    std::fs::create_dir_all(parent).map_err(|source| crate::error::Error::Io {
        path: parent.to_path_buf(),
        source,
    })?;
    let temp = new_path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, text).map_err(|source| crate::error::Error::Io {
        path: temp.clone(),
        source,
    })?;
    if let Err(source) = std::fs::rename(&temp, new_path) {
        let _ = std::fs::remove_file(&temp);
        return Err(crate::error::Error::Io {
            path: new_path.to_path_buf(),
            source,
        });
    }
    if let Err(source) = std::fs::remove_file(old_path) {
        let _ = std::fs::remove_file(new_path);
        return Err(crate::error::Error::Io {
            path: old_path.to_path_buf(),
            source,
        });
    }
    Ok(())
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

    #[test]
    fn rekey_moves_events_to_the_approved_card_id() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("traces/f0001-task.jsonl");
        let new = dir.path().join("traces/e0001-task.jsonl");
        append(
            &old,
            &TraceEvent::now("f0001-task", "planning", TraceKind::StepEntered),
        )
        .unwrap();

        rekey(&old, &new, "e0001-task").unwrap();

        assert!(!old.exists());
        let events = read(&new).unwrap();
        assert_eq!(events[0].card, "e0001-task");
        assert_eq!(events[0].step, "planning");
    }
}
