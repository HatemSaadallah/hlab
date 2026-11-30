//! The changed files as the Git tab lists them: the researcher's work apart from Assay's
//! own records, what discarding each one would do, and what the Commit button takes.

use std::path::Path;

use rlab_core::git::{FileChange, LARGE_FILE_BYTES};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ChangeKind {
    Untracked,
    Added,
    Deleted,
    Renamed,
    Modified,
}

/// What the screen asks before discarding a change, in words that say what will happen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DiscardPrompt {
    pub title: String,
    pub detail: String,
    /// The confirm button.
    pub confirm: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRow {
    pub path: String,
    pub file: String,
    pub folder: String,
    pub kind: ChangeKind,
    pub staged: bool,
    /// Some changes are staged and the file was changed again since.
    pub partly_staged: bool,
    /// For a rename, the name in the last commit.
    pub original: Option<String>,
    pub discard: DiscardPrompt,
}

/// What the Commit button commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum CommitScope {
    Nothing,
    /// Only Assay's records changed (cards, traces, the decision log): not the
    /// researcher's work, so the tab does not ask them to commit.
    OnlyRecords {
        records: u32,
    },
    /// What is staged.
    Staged {
        files: u32,
    },
    /// Nothing is staged: all of the work and Assay's records, apart from files too large
    /// for git.
    Everything {
        work: u32,
        records: u32,
        too_large: u32,
    },
}

/// Assay's own records: listed apart so they do not bury the researcher's work.
pub fn is_record(path: &str) -> bool {
    path.starts_with(".rlab/") || path == "research/decision-log.md"
}

/// A file Commit all leaves out, as automatic commits do: checkpoints and datasets
/// would bloat the history and can exceed what the remote accepts.
pub fn is_too_large(root: &Path, change: &FileChange) -> bool {
    std::fs::metadata(root.join(&change.path))
        .is_ok_and(|meta| meta.is_file() && meta.len() > LARGE_FILE_BYTES)
}

/// The changes Commit all takes when nothing is staged, and the large ones it leaves.
pub struct Everything<'a> {
    pub work: Vec<&'a FileChange>,
    pub records: Vec<&'a FileChange>,
    pub too_large: Vec<&'a FileChange>,
}

pub fn everything<'a>(root: &Path, changes: &'a [FileChange]) -> Everything<'a> {
    let mut sorted = Everything {
        work: Vec::new(),
        records: Vec::new(),
        too_large: Vec::new(),
    };
    for change in changes {
        if is_record(&change.path) {
            sorted.records.push(change);
        } else if is_too_large(root, change) {
            sorted.too_large.push(change);
        } else {
            sorted.work.push(change);
        }
    }
    sorted
}

pub fn commit_scope(root: &Path, changes: &[FileChange]) -> CommitScope {
    let staged = changes.iter().filter(|change| change.staged()).count() as u32;
    if staged > 0 {
        return CommitScope::Staged { files: staged };
    }
    let sorted = everything(root, changes);
    let records = sorted.records.len() as u32;
    match sorted.work.len() as u32 {
        0 if records > 0 => CommitScope::OnlyRecords { records },
        0 => CommitScope::Nothing,
        work => CommitScope::Everything {
            work,
            records,
            too_large: sorted.too_large.len() as u32,
        },
    }
}

/// What the commit box says about what Commit leaves alone, when it leaves anything.
pub fn commit_note(root: &Path, changes: &[FileChange], auto_commit: bool) -> Option<String> {
    if changes.iter().any(FileChange::staged) {
        return None;
    }
    let sorted = everything(root, changes);
    if sorted.work.is_empty() && !sorted.records.is_empty() {
        return Some(if auto_commit {
            "Only Assay's records changed; Assay includes the decision log with the next major step commit.".to_string()
        } else {
            "Only Assay's records changed. Stage them below to commit them yourself.".to_string()
        });
    }
    let limit_mb = LARGE_FILE_BYTES / (1024 * 1024);
    match sorted.too_large.as_slice() {
        [] => None,
        [one] => Some(format!(
            "{} is over {limit_mb} MB, so Commit all leaves it out. Stage it to commit it anyway.",
            one.path
        )),
        many => Some(format!(
            "{} files are over {limit_mb} MB, so Commit all leaves them out. Stage them to commit them anyway.",
            many.len()
        )),
    }
}

fn change_kind(change: &FileChange) -> ChangeKind {
    match change.describe() {
        "untracked" => ChangeKind::Untracked,
        "added" => ChangeKind::Added,
        "deleted" => ChangeKind::Deleted,
        "renamed" => ChangeKind::Renamed,
        _ => ChangeKind::Modified,
    }
}

fn prompt(title: &str, detail: String, confirm: &str) -> DiscardPrompt {
    DiscardPrompt {
        title: title.to_string(),
        detail,
        confirm: confirm.to_string(),
    }
}

/// What discarding `change` does: a file the last commit does not have is deleted for
/// good, a rename goes back to the old name, anything else returns to the last commit.
pub fn discard_prompt(change: &FileChange) -> DiscardPrompt {
    let path = &change.path;
    if change.untracked() {
        return prompt(
            "Delete this new file?",
            format!("{path} has never been committed, so it will be gone for good."),
            "Delete file",
        );
    }
    if change.new_in_index() {
        return prompt(
            "Delete this new file?",
            format!(
                "{path} is staged but has never been committed. Discarding deletes it from the disk for good."
            ),
            "Delete file",
        );
    }
    if let Some(original) = &change.original {
        return prompt(
            "Undo this rename?",
            format!(
                "{path} goes back to being {original}, as in the last commit. Changes made to it since then will be lost."
            ),
            "Undo rename",
        );
    }
    prompt(
        "Throw away these changes?",
        format!(
            "Your changes to {path} since the last commit will be lost. This cannot be undone."
        ),
        "Discard changes",
    )
}

pub fn change_row(change: &FileChange) -> ChangeRow {
    let (folder, file) = change.path.rsplit_once('/').unwrap_or(("", &change.path));
    let worktree = change.code.chars().nth(1).unwrap_or(' ');
    ChangeRow {
        file: file.to_string(),
        folder: folder.to_string(),
        kind: change_kind(change),
        staged: change.staged(),
        partly_staged: change.staged() && worktree != ' ',
        original: change.original.clone(),
        discard: discard_prompt(change),
        path: change.path.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str, code: &str) -> FileChange {
        FileChange {
            path: path.into(),
            code: code.into(),
            original: None,
        }
    }

    #[test]
    fn rlab_records_are_told_apart_from_the_researchers_work() {
        assert!(is_record(".rlab/cards/r0001.md"));
        assert!(is_record("research/decision-log.md"));
        assert!(!is_record("research/notes.md"));
        assert!(!is_record("src/train.py"));
    }

    #[test]
    fn commit_takes_what_is_staged_or_else_everything() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(commit_scope(root, &[]), CommitScope::Nothing);
        let unstaged = [
            change("a.py", " M"),
            change("b.py", "??"),
            change(".rlab/cards/r1.md", " M"),
        ];
        assert_eq!(
            commit_scope(root, &unstaged),
            CommitScope::Everything {
                work: 2,
                records: 1,
                too_large: 0
            }
        );
        let mixed = [change("a.py", "M "), change("b.py", "??")];
        assert_eq!(commit_scope(root, &mixed), CommitScope::Staged { files: 1 });
    }

    #[test]
    fn only_rlab_records_changed_is_not_work_to_commit() {
        let dir = tempfile::tempdir().unwrap();
        let records = [change("research/decision-log.md", " M")];
        assert_eq!(
            commit_scope(dir.path(), &records),
            CommitScope::OnlyRecords { records: 1 }
        );
    }

    #[test]
    fn a_checkpoint_is_left_out_of_commit_all_and_counted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let checkpoint = std::fs::File::create(root.join("model.pt")).unwrap();
        checkpoint.set_len(LARGE_FILE_BYTES + 1).unwrap();
        std::fs::write(root.join("train.py"), "x\n").unwrap();
        let changes = [change("model.pt", "??"), change("train.py", "??")];
        assert_eq!(
            commit_scope(root, &changes),
            CommitScope::Everything {
                work: 1,
                records: 0,
                too_large: 1
            }
        );
        assert_eq!(
            commit_note(root, &changes, true).as_deref(),
            Some(
                "model.pt is over 20 MB, so Commit all leaves it out. Stage it to commit it anyway."
            )
        );
    }

    #[test]
    fn the_commit_box_says_when_only_records_changed() {
        let dir = tempfile::tempdir().unwrap();
        let records = [change("research/decision-log.md", " M")];
        let note = commit_note(dir.path(), &records, true).unwrap();
        assert!(note.contains("Assay includes"), "{note}");
        let by_hand = commit_note(dir.path(), &records, false).unwrap();
        assert!(by_hand.contains("Stage them below"), "{by_hand}");
        assert_eq!(commit_note(dir.path(), &[change("a.py", " M")], true), None);
    }

    #[test]
    fn a_change_row_splits_the_path_and_notices_partial_staging() {
        let row = change_row(&change("src/model/net.py", "MM"));
        assert_eq!(
            (row.folder.as_str(), row.file.as_str()),
            ("src/model", "net.py")
        );
        assert!(row.staged && row.partly_staged);
        let top = change_row(&change("README.md", "??"));
        assert_eq!(top.folder, "");
        assert_eq!(top.kind, ChangeKind::Untracked);
        assert!(!top.staged && !top.partly_staged);
    }

    #[test]
    fn discarding_says_when_a_file_is_deleted_for_good_or_a_rename_undone() {
        let staged_new = discard_prompt(&change("notes.md", "A "));
        assert_eq!(staged_new.title, "Delete this new file?");
        assert!(staged_new.detail.contains("for good"));
        let edited_new = discard_prompt(&change("notes.md", "AM"));
        assert_eq!(edited_new.confirm, "Delete file");
        let rename = FileChange {
            original: Some("old.py".into()),
            ..change("new.py", "R ")
        };
        let undo = discard_prompt(&rename);
        assert_eq!(undo.title, "Undo this rename?");
        assert!(undo.detail.contains("goes back to being old.py"));
        let modified = discard_prompt(&change("a.py", " M"));
        assert_eq!(modified.title, "Throw away these changes?");
    }
}
