//! Offline harness optimization CLI helpers: `rlab harness mine` (weakness mining from
//! project traces & verdicts) and `rlab harness check-diff` (admission guardrail verifying
//! mutable allowlist + RRSI prompt parsimony).

use std::path::Path;
use std::process::Command;

use rlab_core::agent::harness_guard::{
    Change, ChangeKind, check_changes, check_prompt_parsimony, mine_trace_weaknesses,
    parse_name_status_z,
};
use rlab_core::error::{Error, Result};

const PROMPTS_DIR: &str = "assets/prompts";

pub fn mine(project: &Path, json: bool) -> Result<String> {
    let report = mine_trace_weaknesses(project)?;
    if json {
        serde_json::to_string_pretty(&report).map_err(|err| Error::Config(err.to_string()))
    } else {
        Ok(report.markdown())
    }
}

pub fn check_diff(repo: &Path, base: &str, max_growth_ratio: f64) -> Result<String> {
    let changes = candidate_changes(repo, base)?;
    if let Err(rejected) = check_changes(&changes) {
        return Err(Error::Config(format!(
            "candidate harness diff touches files it may not: {}",
            rejected.join(", ")
        )));
    }
    let baseline_bytes = git_prompt_bytes(repo, base)?;
    let candidate_bytes = working_prompt_bytes(&repo.join(PROMPTS_DIR))?;
    check_prompt_parsimony(baseline_bytes, candidate_bytes, max_growth_ratio)
        .map_err(Error::Config)?;
    Ok(format!(
        "OK: {} changed file(s) inside mutable allowlist; prompts {} -> {} bytes.",
        changes.len(),
        baseline_bytes,
        candidate_bytes
    ))
}

/// Every path the working tree changes relative to `base`: tracked edits, additions and
/// deletions (renames split into both sides), plus untracked files that are not ignored.
fn candidate_changes(repo: &Path, base: &str) -> Result<Vec<Change>> {
    let tracked = git(
        repo,
        &["diff", "--name-status", "--no-renames", "-z", base, "--"],
    )?;
    let mut changes = parse_name_status_z(&String::from_utf8_lossy(&tracked))
        .map_err(|err| Error::Config(format!("cannot read git diff: {err}")))?;
    let untracked = git(repo, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    for path in String::from_utf8_lossy(&untracked)
        .split('\0')
        .filter(|path| !path.is_empty())
    {
        changes.push(Change {
            path: path.to_string(),
            kind: ChangeKind::Added,
        });
    }
    Ok(changes)
}

/// Run git in `repo` and return its stdout, failing on a non-zero exit.
fn git(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .map_err(Error::io("git"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Config(format!(
            "git {} failed: {}",
            args.join(" "),
            stderr.trim()
        )));
    }
    Ok(output.stdout)
}

/// Total size of the prompt files tracked at `base`.
fn git_prompt_bytes(repo: &Path, base: &str) -> Result<usize> {
    let list = git(
        repo,
        &[
            "ls-tree",
            "-r",
            "-z",
            "--name-only",
            base,
            "--",
            PROMPTS_DIR,
        ],
    )?;
    let mut total = 0usize;
    for file in String::from_utf8_lossy(&list)
        .split('\0')
        .filter(|file| !file.is_empty())
    {
        total += git(repo, &["show", &format!("{base}:{file}")])?.len();
    }
    Ok(total)
}

/// Total size of every file under `dir`, recursively, counted as git counts them: a
/// symlink is its target text, never what it points to.
fn working_prompt_bytes(dir: &Path) -> Result<usize> {
    if !dir.is_dir() {
        return Ok(0);
    }
    let mut total = 0usize;
    for entry in std::fs::read_dir(dir).map_err(Error::io(dir))? {
        let path = entry.map_err(Error::io(dir))?.path();
        let kind = std::fs::symlink_metadata(&path).map_err(Error::io(&path))?;
        if kind.is_symlink() {
            let target = std::fs::read_link(&path).map_err(Error::io(&path))?;
            total += target.as_os_str().len();
        } else if kind.is_dir() {
            total += working_prompt_bytes(&path)?;
        } else {
            total += kind.len() as usize;
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(repo: &Path, args: &[&str]) {
        git(repo, args).unwrap();
    }

    /// A scratch directory removed when the test ends (this crate has no `tempfile`).
    struct TempRepo(std::path::PathBuf);

    impl TempRepo {
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempRepo {
        fn drop(&mut self) {
            if let Err(err) = std::fs::remove_dir_all(&self.0) {
                eprintln!("could not remove {}: {err}", self.0.display());
            }
        }
    }

    /// A repository whose `HEAD` holds two prompts (one nested) and a protected file.
    fn repo_with_prompt() -> TempRepo {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("rlab-harness-test-{}-{n}", std::process::id());
        let dir = TempRepo(std::env::temp_dir().join(name));
        std::fs::create_dir_all(dir.path()).unwrap();
        let root = dir.path();
        run(root, &["init", "-q"]);
        run(root, &["config", "user.email", "test@example.com"]);
        run(root, &["config", "user.name", "Test"]);
        std::fs::create_dir_all(root.join("assets/prompts/nested")).unwrap();
        std::fs::write(root.join("assets/prompts/agent.md"), "a".repeat(100)).unwrap();
        std::fs::write(root.join("assets/prompts/nested/lead.md"), "b".repeat(100)).unwrap();
        std::fs::write(root.join("gate.rs"), "fn gate() {}").unwrap();
        run(root, &["add", "."]);
        run(
            root,
            &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "base"],
        );
        dir
    }

    #[test]
    fn small_prompt_edit_is_admitted() {
        let dir = repo_with_prompt();
        std::fs::write(dir.path().join("assets/prompts/agent.md"), "a".repeat(110)).unwrap();
        let report = check_diff(dir.path(), "HEAD", 0.15).unwrap();
        assert!(report.contains("200 -> 210"), "{report}");
    }

    #[test]
    fn untracked_protected_file_is_rejected() {
        let dir = repo_with_prompt();
        std::fs::write(dir.path().join("new_gate.rs"), "fn x() {}").unwrap();
        let err = check_diff(dir.path(), "HEAD", 0.15).unwrap_err();
        assert!(err.to_string().contains("new_gate.rs"), "{err}");
    }

    #[test]
    fn staged_rename_out_of_prompts_is_rejected() {
        let dir = repo_with_prompt();
        run(dir.path(), &["mv", "gate.rs", "assets/prompts/gate.rs"]);
        let err = check_diff(dir.path(), "HEAD", 0.15).unwrap_err();
        assert!(err.to_string().contains("gate.rs (protected)"), "{err}");
    }

    #[test]
    fn deleting_the_prompts_is_rejected() {
        let dir = repo_with_prompt();
        std::fs::remove_dir_all(dir.path().join("assets/prompts")).unwrap();
        let err = check_diff(dir.path(), "HEAD", 0.15).unwrap_err();
        assert!(err.to_string().contains("(deleted)"), "{err}");
    }

    #[test]
    fn nested_prompt_growth_counts_against_the_ceiling() {
        let dir = repo_with_prompt();
        let nested = dir.path().join("assets/prompts/nested/lead.md");
        std::fs::write(nested, "b".repeat(200)).unwrap();
        let err = check_diff(dir.path(), "HEAD", 0.15).unwrap_err();
        assert!(err.to_string().contains("parsimony"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_directory_is_counted_as_its_link_text() {
        let dir = repo_with_prompt();
        std::os::unix::fs::symlink(".", dir.path().join("assets/prompts/loop")).unwrap();
        let report = check_diff(dir.path(), "HEAD", 0.15).unwrap();
        assert!(report.contains("200 -> 201"), "{report}");
    }

    #[test]
    fn unknown_base_fails_closed() {
        let dir = repo_with_prompt();
        assert!(check_diff(dir.path(), "no-such-revision", 0.15).is_err());
    }
}
