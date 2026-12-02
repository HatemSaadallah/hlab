//! Which folders may become a project, and what setting one up will do to a folder that
//! already holds files, said before anything is written.

use std::path::{Path, PathBuf};

use hlab_app::projects;
use serde::Serialize;

/// The name the suggested folder ends in, for the researcher to replace.
pub const PLACEHOLDER_NAME: &str = "new-project";

/// Folders under a project folder that `hlab`'s `.gitignore` keeps out of commits.
const IGNORED: [&str; 5] = [".git", ".venv", "data", "models", "artifacts"];

/// Counting stops here: a folder this full is described as "more than" it.
const COUNT_LIMIT: usize = 10_000;

/// Asked before a folder that already holds files (or that the researcher only opened)
/// becomes a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SetupQuestion {
    /// The folder, as `create_project` takes it once confirmed.
    pub folder: String,
    pub title: String,
    /// Exactly what will be written and committed.
    pub detail: String,
}

/// The folder the researcher typed, checked before anything is written.
pub fn new_project_folder(typed: &str) -> Result<PathBuf, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err("Enter the folder path for the new project.".to_string());
    }
    let folder = expand_home(typed);
    if folder.is_relative() {
        return Err("Enter a full folder path, such as ~/research/my-project.".to_string());
    }
    if projects::is_project(&folder) {
        return Err(
            "That folder already contains a research project. Open it instead.".to_string(),
        );
    }
    if folder.is_file() {
        return Err(format!("{} is a file, not a folder.", folder.display()));
    }
    refuse_setup(&folder)?;
    Ok(folder)
}

/// Folders that hold other things than one project: the home folder, the folder new
/// projects go in, and any folder with a project inside it.
pub fn refuse_setup(folder: &Path) -> Result<(), String> {
    let home = hlab_core::util::fs::home_dir();
    if folder.parent().is_none() || home.as_deref().is_some_and(|home| same(home, folder)) {
        return Err(format!(
            "hlab will not turn {} into a project. Choose or create a folder inside it.",
            folder.display()
        ));
    }
    if same(&projects::default_parent(), folder) {
        return Err(format!(
            "{} is where your projects go. Add a name for the new project's folder, such as {}.",
            folder.display(),
            folder.join("my-project").display()
        ));
    }
    if let Some(inner) = project_inside(folder) {
        return Err(format!(
            "{} holds the research project {}. Choose a folder of its own for the new project.",
            folder.display(),
            inner.display()
        ));
    }
    Ok(())
}

/// Set up a project in `folder`: at once when it is new or empty, otherwise only when the
/// researcher confirmed. Returns the question to ask when they have not.
pub fn set_up(
    folder: &Path,
    confirmed: bool,
    global_rules: Option<&Path>,
) -> Result<Option<SetupQuestion>, String> {
    if !confirmed && has_entries(folder) {
        return Ok(Some(question(folder)));
    }
    std::fs::create_dir_all(folder)
        .map_err(|err| format!("Cannot create {}: {err}", folder.display()))?;
    hlab_core::project::scaffold::init(folder, global_rules)
        .map_err(|err| format!("Cannot set up a project in {}: {err}", folder.display()))?;
    Ok(None)
}

/// What setting a project up in `folder` will write and commit.
pub fn question(folder: &Path) -> SetupQuestion {
    let name = projects::folder_name(folder);
    let adds = format!(
        "hlab adds research/, .hlab/, src/, tests/, pyproject.toml and .gitignore to {}, and leaves the files already there as they are.",
        folder.display()
    );
    let git = if hlab_core::git::is_repo(folder) {
        "The folder is already in a git repository: hlab adds its commit hook there and commits nothing.".to_string()
    } else if hlab_core::git::has_identity(folder) {
        format!(
            "It then makes the folder a git repository and commits {} as the first commit.",
            committed(count_files(folder))
        )
    } else {
        "It then makes the folder a git repository; nothing is committed until git knows your name and email.".to_string()
    };
    SetupQuestion {
        folder: folder.display().to_string(),
        title: format!("Set up a research project in “{name}”?"),
        detail: format!("{adds} {git}"),
    }
}

/// `~` and `~/…` name the home folder, as they do in a terminal.
pub fn expand_home(typed: &str) -> PathBuf {
    let home = hlab_core::util::fs::home_dir();
    match (typed.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home,
        (Some(rest), Some(home)) if rest.starts_with('/') || rest.starts_with('\\') => {
            home.join(&rest[1..])
        }
        _ => {
            let trimmed = typed.trim_end_matches('/');
            PathBuf::from(if trimmed.is_empty() { typed } else { trimmed })
        }
    }
}

fn committed(files: usize) -> String {
    match files {
        0 => "the new project files".to_string(),
        1 => "the 1 file already there, with the new project files,".to_string(),
        COUNT_LIMIT.. => format!(
            "the more than {} files already there (apart from data/, models/, artifacts/ and .venv/)",
            group_thousands(COUNT_LIMIT)
        ),
        count => format!(
            "the {} files already there (apart from data/, models/, artifacts/ and .venv/), with the new project files,",
            group_thousands(count)
        ),
    }
}

fn group_thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// Files a first commit would take in, up to `COUNT_LIMIT`.
fn count_files(folder: &Path) -> usize {
    let mut count = 0;
    let mut pending = vec![folder.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                let ignored =
                    dir == folder && IGNORED.iter().any(|name| entry.file_name() == *name);
                if !ignored {
                    pending.push(entry.path());
                }
            } else {
                count += 1;
            }
            if count >= COUNT_LIMIT {
                return count;
            }
        }
    }
    count
}

fn has_entries(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

/// A project directly inside `folder`, such as one of several kept side by side.
fn project_inside(folder: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(folder).ok()?;
    entries
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.is_dir() && projects::is_project(path))
}

fn same(a: &Path, b: &Path) -> bool {
    let resolve = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    resolve(a) == resolve(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_folder_path_is_refused() {
        assert_eq!(
            new_project_folder("   "),
            Err("Enter the folder path for the new project.".to_string())
        );
    }

    #[test]
    fn a_folder_that_already_has_a_project_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        hlab_core::project::scaffold::init(dir.path(), None).unwrap();
        let refused = new_project_folder(&dir.path().display().to_string()).unwrap_err();
        assert!(refused.starts_with("That folder already contains a research project"));
    }

    #[test]
    fn a_relative_path_is_refused_because_it_would_land_anywhere() {
        assert!(
            new_project_folder("my-project")
                .unwrap_err()
                .contains("full folder path")
        );
    }

    #[test]
    fn a_new_folder_inside_an_existing_one_is_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("lpl");
        let typed = format!("  {}  ", folder.display());
        assert_eq!(new_project_folder(&typed), Ok(folder));
    }

    #[test]
    fn the_folder_new_projects_go_in_is_never_a_project_itself() {
        let parent = projects::default_parent();
        let refused = new_project_folder("~/research/").unwrap_err();
        assert!(refused.contains("Add a name"), "{refused}");
        assert!(refuse_setup(&parent).is_err());
    }

    #[test]
    fn the_home_folder_is_never_a_project() {
        assert!(
            new_project_folder("~")
                .unwrap_err()
                .contains("will not turn")
        );
        assert!(refuse_setup(Path::new("/")).is_err());
    }

    #[test]
    fn a_folder_holding_another_project_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("lpl-cifar");
        std::fs::create_dir(&inner).unwrap();
        hlab_core::project::scaffold::init(&inner, None).unwrap();
        let refused = new_project_folder(&dir.path().display().to_string()).unwrap_err();
        assert!(refused.contains("holds the research project"), "{refused}");
    }

    #[test]
    fn a_folder_with_files_is_only_set_up_once_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.md"), "keep me").unwrap();

        let asked = set_up(dir.path(), false, None).unwrap().unwrap();

        assert!(!projects::is_project(dir.path()), "nothing was written");
        assert!(asked.title.starts_with("Set up a research project in"));
        assert!(asked.detail.contains("pyproject.toml"), "{}", asked.detail);
        assert_eq!(set_up(dir.path(), true, None), Ok(None));
        assert!(projects::is_project(dir.path()));
        let kept = std::fs::read_to_string(dir.path().join("notes.md")).unwrap();
        assert_eq!(kept, "keep me");
    }

    #[test]
    fn a_new_or_empty_folder_is_set_up_without_asking() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("lpl");
        assert_eq!(set_up(&folder, false, None), Ok(None));
        assert!(projects::is_project(&folder));
    }

    #[test]
    fn the_question_says_what_the_first_commit_takes_in() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.py", "b.py"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        std::fs::create_dir(dir.path().join("data")).unwrap();
        std::fs::write(dir.path().join("data/huge.bin"), "").unwrap();
        assert_eq!(count_files(dir.path()), 2);
        assert!(committed(2).starts_with("the 2 files already there"));
        assert!(committed(COUNT_LIMIT).contains("more than 10,000 files"));
        assert_eq!(group_thousands(1234567), "1,234,567");
    }

    #[test]
    fn a_folder_already_in_a_repository_is_told_nothing_is_committed() {
        let dir = tempfile::tempdir().unwrap();
        hlab_core::git::init_if_needed(dir.path()).unwrap();
        let inner = dir.path().join("lpl");
        std::fs::create_dir(&inner).unwrap();
        std::fs::write(inner.join("train.py"), "").unwrap();
        assert!(question(&inner).detail.contains("commits nothing"));
    }

    #[test]
    fn a_tilde_means_the_home_folder() {
        let home = hlab_core::util::fs::home_dir().unwrap();
        assert_eq!(expand_home("~/research/lpl"), home.join("research/lpl"));
        assert_eq!(expand_home("~"), home);
        assert_eq!(expand_home("/data/x"), PathBuf::from("/data/x"));
        assert_eq!(expand_home("/data/x/"), PathBuf::from("/data/x"));
        assert_eq!(expand_home("~other/x"), PathBuf::from("~other/x"));
    }
}
