//! Running one checker: Codex, Claude Code, or any command that prints a verdict.
//! Every backend is read-only and gets the same prompt and verdict schema.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::config::{Backend, CheckerConfig};
use super::verdict::{Verdict, schema};
use crate::error::{Error, Result};

/// Files a check needs on disk: the prompt, the schema, and where the answer goes.
pub struct CheckFiles {
    pub dir: PathBuf,
    pub prompt: PathBuf,
    pub schema: PathBuf,
}

impl CheckFiles {
    pub fn write(dir: &Path, prompt: &str) -> Result<CheckFiles> {
        let io_error = |path: &Path| {
            let path = path.to_path_buf();
            move |source| Error::Io { path, source }
        };
        std::fs::create_dir_all(dir).map_err(io_error(dir))?;
        let files = CheckFiles {
            dir: dir.to_path_buf(),
            prompt: dir.join("prompt.md"),
            schema: dir.join("verdict.schema.json"),
        };
        std::fs::write(&files.prompt, prompt).map_err(io_error(&files.prompt))?;
        std::fs::write(&files.schema, schema().to_string()).map_err(io_error(&files.schema))?;
        Ok(files)
    }
}

pub fn run(
    name: &str,
    config: &CheckerConfig,
    root: &Path,
    card_id: &str,
    files: &CheckFiles,
) -> Result<Verdict> {
    let failed = |reason: String| Error::Checker {
        name: name.to_string(),
        reason,
    };
    let prompt = std::fs::read_to_string(&files.prompt).map_err(|err| failed(err.to_string()))?;
    let answer_path = files.dir.join(format!("{name}.answer.json"));
    let mut command = match config.backend {
        Backend::Codex => codex(config, root, files, &answer_path, &prompt),
        Backend::Claude => claude(config, root, files, &prompt),
        Backend::Command => custom(config, root, card_id, files)
            .ok_or_else(|| failed("`command` is empty".into()))?,
    };
    let timeout = Duration::from_secs(config.timeout_min * 60);
    let stdout = run_with_timeout(&mut command, timeout).map_err(failed)?;
    let answer = match config.backend {
        Backend::Codex => std::fs::read_to_string(&answer_path)
            .map_err(|err| failed(format!("no answer file: {err}")))?,
        Backend::Claude => claude_answer(&stdout).map_err(failed)?,
        Backend::Command => stdout,
    };
    serde_json::from_str(answer.trim())
        .map_err(|err| failed(format!("verdict is not valid JSON: {err}")))
}

fn codex(
    config: &CheckerConfig,
    root: &Path,
    files: &CheckFiles,
    answer: &Path,
    prompt: &str,
) -> Command {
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
        .arg(root)
        .arg("--output-schema")
        .arg(&files.schema)
        .arg("-o")
        .arg(answer);
    if let Some(model) = &config.model {
        command.args(["-m", model]);
    }
    command.arg(prompt);
    command
}

fn claude(config: &CheckerConfig, root: &Path, files: &CheckFiles, prompt: &str) -> Command {
    let schema = std::fs::read_to_string(&files.schema).unwrap_or_default();
    let mut command = Command::new("claude");
    command
        .current_dir(root)
        .args([
            "-p",
            "--output-format",
            "json",
            "--allowed-tools",
            "Read,Grep,Glob",
        ])
        .args(["--permission-prompts", "none", "--json-schema", &schema]);
    if let Some(model) = &config.model {
        command.args(["--model", model]);
    }
    command.arg(prompt);
    command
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

fn custom(
    config: &CheckerConfig,
    root: &Path,
    card_id: &str,
    files: &CheckFiles,
) -> Option<Command> {
    let (program, args) = config.command.split_first()?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(root)
        .env("RLAB_PROJECT", root)
        .env("RLAB_CARD", card_id)
        .env("RLAB_CHECK_PROMPT", &files.prompt)
        .env("RLAB_CHECK_SCHEMA", &files.schema);
    Some(command)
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
    Ok(stdout)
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
    fn slow_checker_times_out() {
        let mut command = Command::new("sleep");
        command.arg("5");
        let outcome = run_with_timeout(&mut command, Duration::from_millis(300));
        assert!(outcome.unwrap_err().contains("timed out"));
    }
}
