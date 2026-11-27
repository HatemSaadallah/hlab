//! The code gate: commands from `[gates] code` in `research/rlab.toml` that must all exit 0
//! before a card goes to the checker (by default ruff format, ruff check, pyright, pytest).

use std::path::Path;
use std::process::{Command, Stdio};

use serde::Deserialize;

use crate::error::{Error, Result};

#[derive(Debug, Deserialize, Default)]
struct GatesFile {
    #[serde(default)]
    gates: Gates,
}

#[derive(Debug, Deserialize)]
struct Gates {
    #[serde(default = "default_code")]
    code: Vec<String>,
}

impl Default for Gates {
    fn default() -> Self {
        Gates {
            code: default_code(),
        }
    }
}

fn default_code() -> Vec<String> {
    [
        "uv run ruff format --check",
        "uv run ruff check",
        "uv run pyright",
        "uv run pytest -q",
    ]
    .map(str::to_string)
    .to_vec()
}

pub fn commands(root: &Path) -> Result<Vec<String>> {
    let path = root.join("research/rlab.toml");
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let file: GatesFile =
                toml::from_str(&text).map_err(|err| Error::from(err).in_file(&path))?;
            Ok(file.gates.code)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(default_code()),
        Err(source) => Err(Error::Io { path, source }),
    }
}

/// Run every command; return one reason per failing command. Projects without a
/// `pyproject.toml` have no Python code to gate.
pub fn run(root: &Path) -> Result<Vec<String>> {
    if !root.join("pyproject.toml").exists() {
        return Ok(Vec::new());
    }
    let mut reasons = Vec::new();
    for command in commands(root)? {
        let output = Command::new("sh")
            .args(["-c", &command])
            .current_dir(root)
            .stdin(Stdio::null())
            .output()
            .map_err(|source| Error::Io {
                path: "sh".into(),
                source,
            })?;
        if output.status.success() {
            continue;
        }
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        let tail: Vec<&str> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .rev()
            .take(6)
            .collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        reasons.push(format!("`{command}` failed: {}", tail.join(" | ")));
    }
    Ok(reasons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failing_command_is_reported_with_its_output() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pyproject.toml"), "").unwrap();
        std::fs::create_dir_all(dir.path().join("research")).unwrap();
        std::fs::write(
            dir.path().join("research/rlab.toml"),
            "[gates]\ncode = [\"true\", \"echo 3 errors; exit 1\"]\n",
        )
        .unwrap();
        let reasons = run(dir.path()).unwrap();
        assert_eq!(reasons.len(), 1);
        assert!(reasons[0].contains("3 errors"));
    }

    #[test]
    fn project_without_python_passes() {
        let dir = tempfile::tempdir().unwrap();
        assert!(run(dir.path()).unwrap().is_empty());
    }
}
