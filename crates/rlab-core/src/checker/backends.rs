//! Running one checker: Codex, Claude Code, or any command that prints a verdict.
//! Every backend is read-only and gets the same prompt and verdict schema.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::config::CheckerConfig;
use super::skill_flags;
use super::verdict::{Verdict, schema};
use crate::error::{Error, Result};
use crate::skills::SessionSkills;
use crate::types::CheckerBackend;

/// Files a check needs on disk: the prompt, the schema, and where the answer goes.
pub struct CheckFiles {
    pub dir: PathBuf,
    pub prompt: PathBuf,
    pub schema: PathBuf,
}

impl CheckFiles {
    pub fn write(dir: &Path, prompt: &str) -> Result<CheckFiles> {
        CheckFiles::write_with(dir, prompt, &schema())
    }

    /// The prompt and a schema other than the verdict's, for reviews that answer
    /// something else (a second analysis).
    pub fn write_with(
        dir: &Path,
        prompt: &str,
        answer_schema: &serde_json::Value,
    ) -> Result<CheckFiles> {
        crate::util::fs::create_dir_all(dir)?;
        let files = CheckFiles {
            dir: dir.to_path_buf(),
            prompt: dir.join("prompt.md"),
            schema: dir.join("verdict.schema.json"),
        };
        crate::util::fs::write_atomic(&files.prompt, prompt)?;
        crate::util::fs::write_atomic(&files.schema, answer_schema.to_string())?;
        Ok(files)
    }
}

/// What one review needs: who is reviewing, where, and the prompt and schema files.
pub struct Job<'a> {
    pub name: &'a str,
    pub root: &'a Path,
    pub card_id: &'a str,
    pub files: &'a CheckFiles,
    pub prompt: String,
    /// The Checker role's skills, for programs that can take them.
    pub skills: &'a SessionSkills,
}

impl Job<'_> {
    /// Where a backend that writes its answer to a file puts it.
    pub fn answer_path(&self) -> std::path::PathBuf {
        self.files.dir.join(format!("{}.answer.json", self.name))
    }
}

/// One kind of reviewer. A backend builds the command that reviews the card read-only,
/// and turns what the command produced into verdict JSON.
pub trait Checker {
    fn command(&self, job: &Job) -> std::result::Result<Command, String>;
    fn answer(&self, job: &Job, stdout: String) -> std::result::Result<String, String>;
}

/// Codex in a read-only sandbox, with its answer held to the verdict schema.
pub struct CodexChecker {
    pub model: Option<String>,
}

/// Claude Code in print mode with read-only tools.
pub struct ClaudeChecker {
    pub model: Option<String>,
}

/// Antigravity CLI (`agy`) in print mode with JSON schema and sandbox. Print mode cannot
/// answer permission prompts, so prompts are skipped, but deny rules still apply under
/// `--dangerously-skip-permissions`: [`AGY_CHECKER_SETTINGS`] blocks every write, shell
/// command and MCP call, leaving the checker only able to read what it judges.
pub struct AgyChecker {
    pub model: Option<String>,
}

/// Any program that prints verdict JSON; it gets the prompt and schema paths in its
/// environment (`RLAB_CHECK_PROMPT`, `RLAB_CHECK_SCHEMA`).
pub struct CommandChecker {
    pub command: Vec<String>,
}

impl Checker for CodexChecker {
    fn command(&self, job: &Job) -> std::result::Result<Command, String> {
        let mut command = Command::new("codex");
        command
            .arg("exec")
            .args([
                "--sandbox",
                "read-only",
                "--skip-git-repo-check",
                "--ephemeral",
            ])
            .arg("-C")
            .arg(job.root)
            .arg("--output-schema")
            .arg(&job.files.schema)
            .arg("-o")
            .arg(job.answer_path());
        if let Some(model) = &self.model {
            command.args(["-m", model]);
        }
        command.arg(&job.prompt);
        Ok(command)
    }

    fn answer(&self, job: &Job, _stdout: String) -> std::result::Result<String, String> {
        std::fs::read_to_string(job.answer_path()).map_err(|err| format!("no answer file: {err}"))
    }
}

impl Checker for ClaudeChecker {
    fn command(&self, job: &Job) -> std::result::Result<Command, String> {
        let schema = std::fs::read_to_string(&job.files.schema).map_err(|err| err.to_string())?;
        let mut command = Command::new("claude");
        command
            .current_dir(job.root)
            .args(["-p", "--output-format", "json"])
            .args(["--permission-prompts", "none", "--json-schema", &schema]);
        skill_flags::claude_flags(&mut command, job.skills);
        if let Some(model) = &self.model {
            command.args(["--model", model]);
        }
        command.arg(&job.prompt);
        Ok(command)
    }

    fn answer(&self, _job: &Job, stdout: String) -> std::result::Result<String, String> {
        claude_answer(&stdout)
    }
}

/// Session-only `agy` settings that make the checker read-only.
pub const AGY_CHECKER_SETTINGS: &str =
    r#"{"permissions":{"deny":["write_file(*)","command(*)","mcp(*)"]}}"#;

impl Checker for AgyChecker {
    fn command(&self, job: &Job) -> std::result::Result<Command, String> {
        let mut command = Command::new("agy");
        command
            .current_dir(job.root)
            .arg(format!("--print={}", job.prompt))
            .args([
                "--output-format",
                "json",
                "--sandbox",
                "--dangerously-skip-permissions",
                "--disable-slash-commands",
                "--settings",
                AGY_CHECKER_SETTINGS,
            ])
            .arg("--json-schema")
            .arg(&job.files.schema);
        skill_flags::agy_flags(&mut command, job.skills);
        if let Some(model) = &self.model {
            command.args(["--model", model]);
        }
        Ok(command)
    }

    fn answer(&self, _job: &Job, stdout: String) -> std::result::Result<String, String> {
        agy_answer(&stdout)
    }
}

fn agy_answer(stdout: &str) -> std::result::Result<String, String> {
    let result: Value =
        serde_json::from_str(stdout.trim()).map_err(|err| format!("unreadable output: {err}"))?;
    if result["status"].as_str() == Some("ERROR") {
        return Err(format!("agy reported an error: {}", result["error"]));
    }
    if let Some(response) = result["response"].as_str().filter(|s| !s.trim().is_empty()) {
        return Ok(response.to_string());
    }
    if let Some(inner) = result.get("result").and_then(|v| v["response"].as_str()) {
        return Ok(inner.to_string());
    }
    Ok(stdout.to_string())
}

impl Checker for CommandChecker {
    fn command(&self, job: &Job) -> std::result::Result<Command, String> {
        let (program, args) = self.command.split_first().ok_or("`command` is empty")?;
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(job.root)
            .env("RLAB_PROJECT", job.root)
            .env("RLAB_CARD", job.card_id)
            .env("RLAB_CHECK_PROMPT", &job.files.prompt)
            .env("RLAB_CHECK_SCHEMA", &job.files.schema);
        Ok(command)
    }

    fn answer(&self, _job: &Job, stdout: String) -> std::result::Result<String, String> {
        Ok(stdout.to_string())
    }
}

/// Claude Code prints one JSON result; the verdict is its structured output, or its text.
fn claude_answer(stdout: &str) -> std::result::Result<String, String> {
    let result: Value =
        serde_json::from_str(stdout.trim()).map_err(|err| format!("unreadable output: {err}"))?;
    if result["is_error"].as_bool() == Some(true) {
        return Err(format!("claude reported an error: {}", result["result"]));
    }
    if let Some(structured) = result
        .get("structured_output")
        .filter(|value| !value.is_null())
    {
        return Ok(structured.to_string());
    }
    result["result"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "no result in output".to_string())
}

/// The reviewer a checker's settings describe.
pub fn checker_for(config: &CheckerConfig) -> Box<dyn Checker> {
    match config.backend {
        CheckerBackend::Codex => Box::new(CodexChecker {
            model: config.model.clone(),
        }),
        CheckerBackend::Claude => Box::new(ClaudeChecker {
            model: config.model.clone(),
        }),
        CheckerBackend::Agy => Box::new(AgyChecker {
            model: config.model.clone(),
        }),
        CheckerBackend::Command => Box::new(CommandChecker {
            command: config.command.clone(),
        }),
    }
}

/// Run one checker to a verdict. A checker that cannot run, times out or answers
/// with something that is not a verdict is an error, never a failed review.
pub fn run(
    name: &str,
    config: &CheckerConfig,
    root: &Path,
    card_id: &str,
    files: &CheckFiles,
    skills: &SessionSkills,
) -> Result<Verdict> {
    let answer = run_answer(name, config, root, card_id, files, skills)?;
    first_json(&answer).map_err(|err| {
        // Kept, so an answer Assay could not read can be looked at instead of guessed.
        let kept = files.dir.join(format!("{name}.unreadable.txt"));
        let _ = std::fs::write(&kept, &answer);
        Error::Checker {
            name: name.to_string(),
            reason: format!(
                "verdict is not valid JSON: {err} (the answer is in {})",
                kept.display()
            ),
        }
    })
}

/// The first JSON value in a checker's answer. Some programs print their answer twice
/// (once per line); the first complete one is the answer.
pub fn first_json<T: serde::de::DeserializeOwned>(answer: &str) -> serde_json::Result<T> {
    let mut values = serde_json::Deserializer::from_str(answer.trim()).into_iter::<T>();
    match values.next() {
        Some(value) => value,
        None => serde_json::from_str(answer.trim()),
    }
}

/// Run one checker read-only to its answer, whatever schema `files` holds.
pub fn run_answer(
    name: &str,
    config: &CheckerConfig,
    root: &Path,
    card_id: &str,
    files: &CheckFiles,
    skills: &SessionSkills,
) -> Result<String> {
    let failed = |reason: String| Error::Checker {
        name: name.to_string(),
        reason,
    };
    let prompt = std::fs::read_to_string(&files.prompt).map_err(|err| failed(err.to_string()))?;
    let job = Job {
        name,
        root,
        card_id,
        files,
        prompt,
        skills,
    };
    let checker = checker_for(config);
    let mut command = checker.command(&job).map_err(failed)?;
    let timeout = Duration::from_secs(config.timeout_min * 60);
    let stdout = run_with_timeout(&mut command, timeout).map_err(failed)?;
    checker.answer(&job, stdout).map_err(failed)
}

/// Run to completion with stdin closed (Codex waits on stdin otherwise) and return
/// stdout. A non-zero exit or a timeout is an error, never a failed verdict.
fn run_with_timeout(
    command: &mut Command,
    timeout: Duration,
) -> std::result::Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("cannot start: {err}"))?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let out_reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).map(|_| text)
    });
    let err_reader = std::thread::spawn(move || {
        let mut text = String::new();
        stderr.read_to_string(&mut text).map(|_| text)
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|err| err.to_string())? {
            break status;
        }
        if started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "timed out after {} minutes",
                timeout.as_secs() / 60
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let stdout = out_reader
        .join()
        .ok()
        .and_then(std::result::Result::ok)
        .unwrap_or_default();
    let stderr = err_reader
        .join()
        .ok()
        .and_then(std::result::Result::ok)
        .unwrap_or_default();
    if !status.success() {
        let tail: String = stderr.lines().rev().take(5).collect::<Vec<_>>().join(" | ");
        return Err(format!("exited with {status}: {tail}"));
    }
    Ok(stdout.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_structured_output_is_preferred() {
        let stdout = r#"{"is_error":false,"result":"text","structured_output":{"verdict":"pass"}}"#;
        assert_eq!(claude_answer(stdout).unwrap(), r#"{"verdict":"pass"}"#);
    }

    #[test]
    fn claude_error_is_not_a_verdict() {
        let stdout = r#"{"is_error":true,"result":"usage limit reached"}"#;
        assert!(claude_answer(stdout).is_err());
    }

    #[test]
    fn agy_checker_denies_writes_commands_and_mcp_calls() {
        let settings: Value = serde_json::from_str(AGY_CHECKER_SETTINGS).unwrap();
        let deny = settings["permissions"]["deny"].as_array().unwrap();
        for rule in ["write_file(*)", "command(*)", "mcp(*)"] {
            assert!(deny.iter().any(|value| value == rule), "{rule}");
        }
        let dir = tempfile::tempdir().unwrap();
        let files = CheckFiles {
            dir: dir.path().to_path_buf(),
            prompt: dir.path().join("prompt.md"),
            schema: dir.path().join("schema.json"),
        };
        let job = Job {
            name: "agy",
            root: dir.path(),
            card_id: "e0001",
            files: &files,
            prompt: "review".into(),
            skills: &SessionSkills::default(),
        };
        let command = AgyChecker { model: None }.command(&job).unwrap();
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let at = args.iter().position(|arg| arg == "--settings").unwrap();
        assert_eq!(args[at + 1], AGY_CHECKER_SETTINGS);
    }

    #[test]
    fn slow_checker_times_out() {
        let mut command = Command::new("sleep");
        command.arg("5");
        let outcome = run_with_timeout(&mut command, Duration::from_millis(300));
        assert!(outcome.unwrap_err().contains("timed out"));
    }

    #[test]
    fn an_answer_printed_twice_is_read_once() {
        let once = r#"{"verdict":"pass","summary":"ok","findings":[]}"#;
        let verdict: Verdict = first_json(&format!("{once}\n{once}\n")).unwrap();
        assert_eq!(verdict.summary, "ok");
        assert!(first_json::<Verdict>("not json").is_err());
    }
}
