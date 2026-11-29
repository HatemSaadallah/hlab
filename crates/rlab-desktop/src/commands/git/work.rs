//! What each git button does, as plain functions of the project folder. They block (git,
//! gh, the network), so commands run them on a blocking task. Each returns the line shown
//! to the researcher afterwards, or an error in their words.

use std::path::Path;

use rlab_core::git::{self, FileChange, github};
use rlab_core::project::{decisions, settings};

use super::changes::everything;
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
    if change.untracked() || change.new_in_index() {
        return Ok(format!("Deleted {path}."));
    }
    match &change.original {
        Some(original) => Ok(format!("Undid the rename: {original} is back.")),
        None => Ok(format!("Threw away the changes to {path}.")),
    }
}

/// Commit what is staged, or everything when nothing is (as VS Code does) apart from
/// files too large for git, and note the commit in the decision log. Returns the commit's
/// short hash and the message to show.
pub fn commit(root: &Path, message: &str) -> Result<(String, String), String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("Write a commit message first.".to_string());
    }
    let status = git::status(root).map_err(plain)?;
    if status.changes.is_empty() {
        return Err("There is nothing to commit.".to_string());
    }
    let (hash, left_out) = if status.changes.iter().any(FileChange::staged) {
        refuse_staged_outside(root)?;
        (git::commit(root, message).map_err(plain)?, Vec::new())
    } else {
        commit_all(root, message, &status.changes)?
    };
    let logged = decisions::by_researcher(root, None, &format!("Committed {hash}: {message}"));
    let mut note = match logged {
        Ok(()) => format!("Committed {hash}."),
        Err(err) => format!("Committed {hash}, but the decision log could not be written: {err}"),
    };
    if !left_out.is_empty() {
        note.push(' ');
        note.push_str(&left_out_note(&left_out));
    }
    Ok((hash, note))
}

/// `git commit` takes everything staged in the repository. In a project inside a larger
/// repository, files staged outside the project would go into this project's commit.
fn refuse_staged_outside(root: &Path) -> Result<(), String> {
    let outside = git::staged_outside(root).map_err(plain)?;
    if outside.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Files outside this project are staged in the enclosing repository ({}). Commit or unstage them there first, so this commit holds only the project's files.",
        outside.join(", ")
    ))
}

/// Commit all the work and Assay's records, leaving out files over the size limit.
/// Returns the hash and the files left out.
fn commit_all(
    root: &Path,
    message: &str,
    changes: &[FileChange],
) -> Result<(String, Vec<String>), String> {
    let sorted = everything(root, changes);
    let left_out: Vec<String> = sorted
        .too_large
        .iter()
        .map(|change| change.path.clone())
        .collect();
    if sorted.work.is_empty() {
        return Err(if left_out.is_empty() {
            "Only Assay's records changed; Assay commits them as substeps finish.".to_string()
        } else {
            format!(
                "{} Stage them to commit them anyway.",
                left_out_note(&left_out)
            )
        });
    }
    let paths: Vec<String> = sorted
        .work
        .iter()
        .chain(&sorted.records)
        .map(|change| change.path.clone())
        .collect();
    let hash = git::commit_only(root, &paths, message)
        .map_err(plain)?
        .ok_or_else(|| "There is nothing to commit.".to_string())?;
    Ok((hash, left_out))
}

/// "Left 1 file over 20 MB out (model.pt): add it to .gitignore, or stage it to commit it."
fn left_out_note(paths: &[String]) -> String {
    let limit_mb = git::LARGE_FILE_BYTES / (1024 * 1024);
    let (files, it) = if paths.len() == 1 {
        ("1 file".to_string(), "it")
    } else {
        (format!("{} files", paths.len()), "them")
    };
    format!(
        "Left {files} over {limit_mb} MB out ({}): add {it} to .gitignore, or stage {it} to commit {it}.",
        paths.join(", ")
    )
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

/// Pull, and say how many commits came in: counted from what the branch was on before
/// and after, since the pull fetches anything new first.
pub fn pull(root: &Path) -> Outcome {
    let before = git::head(root);
    git::pull(root).map_err(plain)?;
    let came = match git::head(root) {
        Some(after) => git::commits_between(root, before.as_deref(), &after).map_err(plain)?,
        None => 0,
    };
    Ok(match came {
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
    if git::head(root).is_none() {
        return Err(
            "Commit your files first: publishing pushes the branch, and it has no commits yet."
                .to_string(),
        );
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
#[path = "work_tests.rs"]
mod tests;
