//! Which remote repository a project belongs to, and pushing to it.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{git, status};
use crate::error::{Error, Result};

const REMOTE: &str = "origin";

/// The URL of the project's `origin`, or `None` when it has no remote yet.
pub fn remote_url(root: &Path) -> Result<Option<String>> {
    let remotes = git(root, &["remote"])?;
    if !remotes.lines().any(|name| name.trim() == REMOTE) {
        return Ok(None);
    }
    let url = git(root, &["remote", "get-url", REMOTE])?;
    Ok(Some(url.trim().to_string()))
}

/// Connect the project to `url` as `origin`, replacing any earlier one.
pub fn set_remote(root: &Path, url: &str) -> Result<()> {
    let url = url.trim();
    if url.is_empty() || url.chars().any(char::is_whitespace) {
        return Err(Error::Config(
            "enter a repository URL, e.g. git@github.com:you/project.git".to_string(),
        ));
    }
    if remote_url(root)?.is_some() {
        git(root, &["remote", "set-url", REMOTE, url]).map(|_| ())
    } else {
        git(root, &["remote", "add", REMOTE, url]).map(|_| ())
    }
}

/// Push the current branch; the first push also sets its upstream.
pub fn push(root: &Path) -> Result<String> {
    let state = status(root)?;
    if remote_url(root)?.is_none() {
        return Err(Error::Config(
            "this project has no remote repository yet; connect one in the Git tab".to_string(),
        ));
    }
    if state.upstream.is_some() {
        git(root, &["push"])
    } else {
        git(root, &["push", "--set-upstream", REMOTE, &state.branch])
    }
}

/// Create a GitHub repository named `name` with the GitHub CLI (`gh`, signed in by the
/// user), connect it as `origin` and push. Private unless `public`.
pub fn create_github_repo(root: &Path, name: &str, public: bool) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Config("enter a name for the repository".to_string()));
    }
    let visibility = if public { "--public" } else { "--private" };
    let output = Command::new("gh")
        .args([
            "repo", "create", name, visibility, "--source", ".", "--remote", REMOTE, "--push",
        ])
        .current_dir(root)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(Error::io("gh"))?;
    if !output.status.success() {
        return Err(Error::Config(format!(
            "gh repo create: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn pull(root: &Path) -> Result<String> {
    git(root, &["pull", "--ff-only"])
}

pub fn fetch(root: &Path) -> Result<String> {
    git(root, &["fetch", "--prune"])
}

/// Like VS Code's Sync: bring in what is new on the remote, then send what is new here.
pub fn sync(root: &Path) -> Result<String> {
    if super::status(root)?.upstream.is_some() {
        pull(root)?;
    }
    push(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "-b", "main"]).unwrap();
        dir
    }

    #[test]
    fn a_new_repository_has_no_remote() {
        assert_eq!(remote_url(repo().path()).unwrap(), None);
    }

    #[test]
    fn setting_the_remote_twice_replaces_it() {
        let dir = repo();
        set_remote(dir.path(), "git@example.org:a/one.git").unwrap();
        set_remote(dir.path(), "git@example.org:a/two.git").unwrap();
        assert_eq!(
            remote_url(dir.path()).unwrap().as_deref(),
            Some("git@example.org:a/two.git")
        );
    }

    #[test]
    fn urls_with_spaces_are_refused() {
        assert!(set_remote(repo().path(), "not a url").is_err());
    }

    #[test]
    fn pushing_without_a_remote_explains_what_to_do() {
        let error = push(repo().path()).unwrap_err().to_string();
        assert!(error.contains("no remote repository"), "{error}");
    }
}
