//! What the Git tab shows, read from git off the engine thread: the branch and its remote,
//! the changes (the researcher's work apart from Assay's own records), the automation
//! settings and the recent commits.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use rlab_core::git::{self, Commit, FileChange, Status, github};
use rlab_core::project::settings;
use serde::Serialize;

use super::changes::{ChangeRow, CommitScope, change_row, commit_note, commit_scope, is_record};
use super::flight::Busy;

/// Commits listed under "Recent commits".
const RECENT_COMMITS: usize = 8;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GitOverview {
    pub is_repo: bool,
    /// The network or git action running now; every git button waits for it.
    pub busy: Option<Busy>,
    /// `None` when the folder is not in a repository.
    pub repo: Option<RepoView>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoView {
    pub branch: String,
    /// The remote branch this one follows; `None` until it is published.
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub remote: Option<RemoteView>,
    /// What is not in sync, in words; `None` when everything is.
    pub sync_note: Option<String>,
    pub work: Vec<ChangeRow>,
    pub records: Vec<ChangeRow>,
    pub commit: CommitScope,
    /// What Commit leaves alone, in words: large files, or that only records changed.
    pub commit_note: Option<String>,
    pub recent: Vec<CommitRow>,
    /// Whether the branch has a commit yet: publishing needs one to push.
    pub has_commits: bool,
    /// The enclosing repository's folder, when the project is a folder inside it.
    pub inside: Option<String>,
    /// Changes whenever the status or a changed file does, so an open diff is read again
    /// only then.
    pub revision: String,
    pub auto_commit: bool,
    pub auto_push: bool,
    /// The name offered when publishing to GitHub.
    pub suggested_name: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemoteView {
    pub url: String,
    /// `owner/name` for a GitHub remote.
    pub slug: Option<String>,
    /// The repository's page on GitHub.
    pub web_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CommitRow {
    pub hash: String,
    pub subject: String,
    pub author: String,
    /// Unix seconds.
    pub time: f64,
}

pub fn read(root: &Path, busy: Option<Busy>) -> Result<GitOverview, String> {
    if !git::is_repo(root) {
        return Ok(GitOverview {
            is_repo: false,
            busy,
            repo: None,
        });
    }
    let repo = read_repo(root).map_err(|err| err.to_string())?;
    Ok(GitOverview {
        is_repo: true,
        busy,
        repo: Some(repo),
    })
}

fn read_repo(root: &Path) -> rlab_core::Result<RepoView> {
    let status = git::status(root)?;
    let inside = if git::prefix(root)?.is_empty() {
        None
    } else {
        Some(git::top_level(root)?)
    };
    let remote = git::remote_url(root)?;
    let log = git::log(root, RECENT_COMMITS)?;
    let automation = settings::load_git(root)?;
    let (records, work): (Vec<&FileChange>, Vec<&FileChange>) = status
        .changes
        .iter()
        .partition(|change| is_record(&change.path));
    Ok(RepoView {
        sync_note: sync_note(&status),
        commit: commit_scope(root, &status.changes),
        commit_note: commit_note(root, &status.changes, automation.auto_commit),
        revision: revision(root, &status),
        has_commits: !log.is_empty(),
        inside,
        remote: remote.map(remote_view),
        work: work.into_iter().map(change_row).collect(),
        records: records.into_iter().map(change_row).collect(),
        recent: log.into_iter().map(commit_row).collect(),
        auto_commit: automation.auto_commit,
        auto_push: automation.auto_push,
        suggested_name: super::names::suggested_repo_name(root),
        branch: status.branch,
        upstream: status.upstream,
        ahead: status.ahead,
        behind: status.behind,
    })
}

fn remote_view(url: String) -> RemoteView {
    let web = github::web_repo(&url);
    RemoteView {
        slug: web.as_ref().map(|(slug, _)| slug.clone()),
        web_url: web.map(|(_, page)| page),
        url,
    }
}

/// A fingerprint of the status and of every changed file's size and time.
fn revision(root: &Path, status: &Status) -> String {
    let mut hasher = DefaultHasher::new();
    status.hash(&mut hasher);
    for change in &status.changes {
        let meta = std::fs::metadata(root.join(&change.path)).ok();
        meta.as_ref().map(std::fs::Metadata::len).hash(&mut hasher);
        meta.and_then(|meta| meta.modified().ok()).hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

fn commit_row(commit: Commit) -> CommitRow {
    CommitRow {
        hash: commit.hash,
        subject: commit.subject,
        author: commit.author,
        time: commit.time as f64,
    }
}

fn commits(count: u32) -> String {
    if count == 1 {
        "1 commit".to_string()
    } else {
        format!("{count} commits")
    }
}

/// What is not in sync, in words, or nothing when everything is.
pub fn sync_note(status: &Status) -> Option<String> {
    if status.upstream.is_none() {
        return Some(format!(
            "The branch {} is not on the remote yet. Publish it to push your commits.",
            status.branch
        ));
    }
    match (status.ahead, status.behind) {
        (0, 0) => None,
        (ahead, 0) => Some(format!(
            "{} on this computer {} not on the remote yet. Sync pushes {}.",
            commits(ahead),
            if ahead == 1 { "is" } else { "are" },
            if ahead == 1 { "it" } else { "them" }
        )),
        (0, behind) => Some(format!(
            "{} on the remote {} not here yet. Sync pulls {}.",
            commits(behind),
            if behind == 1 { "is" } else { "are" },
            if behind == 1 { "it" } else { "them" }
        )),
        (ahead, behind) => Some(format!(
            "{} here and {} on the remote are not in both places. Sync pulls, then pushes.",
            commits(ahead),
            commits(behind)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::git::testing::repo;

    fn status(upstream: Option<&str>, ahead: u32, behind: u32) -> Status {
        Status {
            branch: "main".into(),
            upstream: upstream.map(str::to_string),
            ahead,
            behind,
            changes: Vec::new(),
        }
    }

    #[test]
    fn the_sync_note_says_what_is_out_of_step_in_words() {
        assert_eq!(sync_note(&status(Some("origin/main"), 0, 0)), None);
        assert_eq!(
            sync_note(&status(Some("origin/main"), 1, 0)).unwrap(),
            "1 commit on this computer is not on the remote yet. Sync pushes it."
        );
        assert_eq!(
            sync_note(&status(Some("origin/main"), 0, 3)).unwrap(),
            "3 commits on the remote are not here yet. Sync pulls them."
        );
        assert!(
            sync_note(&status(Some("origin/main"), 2, 1))
                .unwrap()
                .contains("2 commits here and 1 commit on the remote")
        );
        assert!(
            sync_note(&status(None, 0, 0))
                .unwrap()
                .starts_with("The branch main is not on the remote yet")
        );
    }

    #[test]
    fn a_plain_folder_is_not_a_repository() {
        let dir = tempfile::tempdir().unwrap();
        let overview = read(dir.path(), None).unwrap();
        assert!(!overview.is_repo && overview.repo.is_none());
    }

    #[test]
    fn the_overview_groups_changes_and_lists_commits() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("train.py"), "print(1)\n").unwrap();
        std::fs::create_dir_all(root.join(".rlab")).unwrap();
        std::fs::write(root.join(".rlab/trace.json"), "{}\n").unwrap();
        let repo = read(root, None).unwrap().repo.unwrap();
        assert_eq!(repo.branch, "main");
        assert!(repo.remote.is_none());
        assert_eq!(repo.work.len(), 1);
        assert_eq!(repo.work[0].path, "train.py");
        assert_eq!(repo.records.len(), 1);
        assert_eq!(
            repo.commit,
            CommitScope::Everything {
                work: 1,
                records: 1,
                too_large: 0
            }
        );
        assert_eq!(repo.recent.len(), 1);
        assert!(repo.recent[0].time > 0.0);
        assert!(repo.auto_commit);
        assert!(repo.has_commits);
        assert_eq!(repo.inside, None);
    }

    #[test]
    fn a_project_inside_a_larger_repository_lists_only_its_own_changes() {
        let dir = repo();
        let outer = dir.path();
        let project = outer.join("lpl");
        std::fs::create_dir_all(project.join(".rlab")).unwrap();
        std::fs::write(outer.join("dotfile"), "x\n").unwrap();
        std::fs::write(project.join("train.py"), "x\n").unwrap();
        std::fs::write(project.join(".rlab/trace.json"), "{}\n").unwrap();
        let repo = read(&project, None).unwrap().repo.unwrap();
        let work: Vec<&str> = repo.work.iter().map(|row| row.path.as_str()).collect();
        assert_eq!(work, ["train.py"]);
        assert_eq!(repo.records[0].path, ".rlab/trace.json");
        let top = std::fs::canonicalize(outer).unwrap();
        assert_eq!(repo.inside.as_deref(), top.to_str());
    }

    #[test]
    fn the_revision_changes_when_a_changed_file_is_written_again() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("README.md"), "one\n").unwrap();
        let before = read(root, None).unwrap().repo.unwrap().revision;
        assert_eq!(read(root, None).unwrap().repo.unwrap().revision, before);
        std::fs::write(root.join("README.md"), "two, longer\n").unwrap();
        assert_ne!(read(root, None).unwrap().repo.unwrap().revision, before);
    }

    #[test]
    fn a_github_remote_gets_its_page() {
        let view = remote_view("git@github.com:me/lpl.git".into());
        assert_eq!(view.slug.as_deref(), Some("me/lpl"));
        assert_eq!(view.web_url.as_deref(), Some("https://github.com/me/lpl"));
        let other = remote_view("https://gitlab.com/me/lpl.git".into());
        assert_eq!((other.slug, other.web_url), (None, None));
    }
}
