//! What each git button does, as plain functions of the project folder. They block (git,
//! gh, the network), so commands run them on a blocking task. Each returns the line shown
//! to the researcher afterwards, or an error in their words.

use std::path::Path;

use rlab_core::git::{self, FileChange, github};
use rlab_core::project::{decisions, settings};

use super::names::repo_name_problem;
use super::plain::from_error as plain;

type Outcome = Result<String, String>;

pub fn init(root: &Path) -> Outcome {
    match git::init_if_needed(root).map_err(plain)? {
        true => Ok("Started a git repository. Your files are not committed yet.".to_string()),
        false => Ok("This folder is already in a git repository.".to_string()),
    }
}

fn find_change(root: &Path, path: &str) -> Result<FileChange, String> {
    git::status(root)
        .map_err(plain)?
        .changes
        .into_iter()
        .find(|change| change.path == path)
        .ok_or_else(|| format!("{path} has no changes any more."))
}

pub fn stage(root: &Path, paths: &[String]) -> Result<(), String> {
    paths
        .iter()
        .try_for_each(|path| git::stage(root, path).map_err(plain))
}

pub fn unstage(root: &Path, paths: &[String]) -> Result<(), String> {
    paths
        .iter()
        .try_for_each(|path| git::unstage(root, path).map_err(plain))
}

pub fn discard(root: &Path, path: &str) -> Outcome {
    let change = find_change(root, path)?;
    git::discard(root, &change).map_err(plain)?;
    if change.untracked() {
        Ok(format!("Deleted {path}."))
    } else {
        Ok(format!("Threw away the changes to {path}."))
    }
}

/// Commit what is staged, or everything when nothing is (as VS Code does), and note the
/// commit in the decision log. Returns the commit's short hash and the message to show.
pub fn commit(root: &Path, message: &str) -> Result<(String, String), String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("Write a commit message first.".to_string());
    }
    let status = git::status(root).map_err(plain)?;
    if status.changes.is_empty() {
        return Err("There is nothing to commit.".to_string());
    }
    let hash = if status.changes.iter().any(FileChange::staged) {
        git::commit(root, message)
    } else {
        git::commit_everything(root, message)
    }
    .map_err(plain)?;
    let logged = decisions::by_researcher(root, None, &format!("Committed {hash}: {message}"));
    let note = match logged {
        Ok(()) => format!("Committed {hash}."),
        Err(err) => format!("Committed {hash}, but the decision log could not be written: {err}"),
    };
    Ok((hash, note))
}

/// Commit, then sync; a sync that fails still leaves the commit made.
pub fn commit_and_sync(root: &Path, message: &str) -> Outcome {
    let (hash, _) = commit(root, message)?;
    match git::sync(root) {
        Ok(_) => Ok(format!("Committed {hash} and synced with the remote.")),
        Err(err) => Err(format!(
            "Committed {hash}, but syncing failed. {}",
            plain(err)
        )),
    }
}

/// Like VS Code's Sync: pull what is new on the remote, then push; or publish the branch
/// when the remote does not have it yet.
pub fn sync(root: &Path) -> Outcome {
    let published = git::status(root).map_err(plain)?.upstream.is_some();
    git::sync(root).map_err(plain)?;
    if published {
        Ok("Synced with the remote.".to_string())
    } else {
        Ok("Published the branch. Sync from now on keeps it up to date.".to_string())
    }
}

pub fn pull(root: &Path) -> Outcome {
    let behind = git::status(root).map_err(plain)?.behind;
    git::pull(root).map_err(plain)?;
    Ok(match behind {
        0 => "Pulled; nothing was new on the remote.".to_string(),
        1 => "Pulled 1 commit.".to_string(),
        n => format!("Pulled {n} commits."),
    })
}

pub fn push(root: &Path) -> Outcome {
    git::push(root).map_err(plain)?;
    Ok("Pushed to the remote.".to_string())
}

pub fn fetch(root: &Path) -> Outcome {
    git::fetch(root).map_err(plain)?;
    let behind = git::status(root).map_err(plain)?.behind;
    Ok(fetched_note(behind))
}

pub fn fetched_note(behind: u32) -> String {
    match behind {
        0 => "Fetched. This branch has everything the remote has.".to_string(),
        1 => "Fetched. 1 commit on the remote is not here yet; Sync pulls it.".to_string(),
        n => format!("Fetched. {n} commits on the remote are not here yet; Sync pulls them."),
    }
}

pub fn change_remote(root: &Path, url: &str) -> Outcome {
    git::set_remote(root, url).map_err(plain)?;
    Ok("Remote saved.".to_string())
}

pub fn connect(root: &Path, url: &str) -> Outcome {
    git::set_remote(root, url).map_err(plain)?;
    Ok(format!(
        "Connected to {}. Sync to push your commits.",
        url.trim()
    ))
}

pub fn remove_remote(root: &Path) -> Outcome {
    github::remove_remote(root).map_err(plain)?;
    Ok("Removed the remote. Your commits are still here.".to_string())
}

/// The git URL a repository from the researcher's GitHub list is connected with.
pub fn clone_url(repo: &github::RemoteRepo) -> String {
    format!("{}.git", repo.url.trim_end_matches('/'))
}

pub fn publish(root: &Path, name: &str, public: bool) -> Outcome {
    if let Some(problem) = repo_name_problem(name) {
        return Err(problem);
    }
    let url = git::create_github_repo(root, name.trim(), public).map_err(plain)?;
    Ok(format!("Published to {url}"))
}

pub fn save_automation(root: &Path, auto_commit: bool, auto_push: bool) -> Outcome {
    let next = settings::GitSettings {
        auto_commit,
        auto_push,
    };
    settings::save_git(root, &next).map_err(plain)?;
    Ok("Git settings saved.".to_string())
}

pub fn sign_out(login: &str) -> Outcome {
    github::sign_out(login).map_err(plain)?;
    Ok(format!("Signed out of GitHub ({login})."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::git::testing::{git_in, repo, repo_with_remote};

    #[test]
    fn commit_needs_a_message_and_something_to_commit() {
        let dir = repo();
        assert_eq!(
            commit(dir.path(), "  ").unwrap_err(),
            "Write a commit message first."
        );
        assert_eq!(
            commit(dir.path(), "Tidy").unwrap_err(),
            "There is nothing to commit."
        );
    }

    #[test]
    fn commit_takes_only_what_is_staged_and_logs_the_decision() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("a.py"), "a\n").unwrap();
        std::fs::write(root.join("b.py"), "b\n").unwrap();
        stage(root, &["a.py".to_string()]).unwrap();
        let (hash, note) = commit(root, "Add a").unwrap();
        assert_eq!(note, format!("Committed {hash}."));
        let left: Vec<String> = git::status(root)
            .unwrap()
            .changes
            .into_iter()
            .map(|c| c.path)
            .collect();
        assert!(left.contains(&"b.py".to_string()) && !left.contains(&"a.py".to_string()));
        let log = std::fs::read_to_string(decisions::path(root)).unwrap();
        assert!(log.contains(&format!("Committed {hash}: Add a")), "{log}");
    }

    #[test]
    fn commit_with_nothing_staged_takes_everything() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("a.py"), "a\n").unwrap();
        commit(root, "Add a").unwrap();
        let left = git::status(root).unwrap().changes;
        assert!(left.iter().all(|change| change.path != "a.py"), "{left:?}");
    }

    #[test]
    fn discarding_a_new_file_deletes_it_and_a_changed_one_restores_it() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("scratch.py"), "x\n").unwrap();
        assert_eq!(discard(root, "scratch.py").unwrap(), "Deleted scratch.py.");
        assert!(!root.join("scratch.py").exists());
        std::fs::write(root.join("README.md"), "changed\n").unwrap();
        discard(root, "README.md").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("README.md")).unwrap(),
            "# test\n"
        );
        assert!(
            discard(root, "README.md")
                .unwrap_err()
                .contains("no changes")
        );
    }

    #[test]
    fn sync_publishes_the_branch_first_then_keeps_it_in_step() {
        let (dir, _remote) = repo_with_remote();
        let root = dir.path();
        assert!(sync(root).unwrap().starts_with("Published the branch"));
        std::fs::write(root.join("a.py"), "a\n").unwrap();
        let (hash, _) = commit(root, "Add a").unwrap();
        assert_eq!(git::status(root).unwrap().ahead, 1);
        assert_eq!(sync(root).unwrap(), "Synced with the remote.");
        assert_eq!(git::status(root).unwrap().ahead, 0);
        std::fs::write(root.join("b.py"), "b\n").unwrap();
        let synced = commit_and_sync(root, "Add b").unwrap();
        assert!(synced.contains("synced"), "{synced}");
        assert!(!hash.is_empty());
    }

    #[test]
    fn fetch_and_pull_count_what_came_from_the_remote() {
        let (dir, remote) = repo_with_remote();
        let root = dir.path();
        sync(root).unwrap();
        let other = tempfile::tempdir().unwrap();
        git_in(
            other.path(),
            &["clone", "-q", &remote.path().display().to_string(), "."],
        );
        git_in(other.path(), &["config", "user.email", "other@example.com"]);
        git_in(other.path(), &["config", "user.name", "Other"]);
        std::fs::write(other.path().join("c.py"), "c\n").unwrap();
        git_in(other.path(), &["add", "c.py"]);
        git_in(other.path(), &["commit", "-q", "-m", "Add c"]);
        git_in(other.path(), &["push", "-q"]);
        assert_eq!(fetch(root).unwrap(), fetched_note(1));
        assert_eq!(pull(root).unwrap(), "Pulled 1 commit.");
        assert!(root.join("c.py").exists());
    }

    #[test]
    fn a_remote_can_be_connected_changed_and_removed() {
        let dir = repo();
        let root = dir.path();
        assert!(
            connect(root, " git@github.com:me/lpl.git ")
                .unwrap()
                .starts_with("Connected to git@github.com:me/lpl.git.")
        );
        change_remote(root, "git@github.com:me/other.git").unwrap();
        assert_eq!(
            git::remote_url(root).unwrap().as_deref(),
            Some("git@github.com:me/other.git")
        );
        remove_remote(root).unwrap();
        assert_eq!(git::remote_url(root).unwrap(), None);
        assert!(
            connect(root, "not a url")
                .unwrap_err()
                .starts_with("Enter a repository URL")
        );
    }

    #[test]
    fn a_listed_repository_connects_with_its_git_url() {
        let repo = github::RemoteRepo {
            name_with_owner: "me/lpl".into(),
            is_private: true,
            url: "https://github.com/me/lpl".into(),
        };
        assert_eq!(clone_url(&repo), "https://github.com/me/lpl.git");
    }

    #[test]
    fn publishing_checks_the_name_before_asking_github() {
        let dir = repo();
        assert!(
            publish(dir.path(), "my project", false)
                .unwrap_err()
                .contains("spaces")
        );
    }

    #[test]
    fn automation_settings_are_saved_to_the_project() {
        let dir = repo();
        save_automation(dir.path(), false, true).unwrap();
        let saved = settings::load_git(dir.path()).unwrap();
        assert!(!saved.auto_commit && saved.auto_push);
    }
}
