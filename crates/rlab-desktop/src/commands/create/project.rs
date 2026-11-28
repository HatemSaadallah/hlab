//! Creating a project in a new folder, and opening a folder as a project (§10, §25).

use std::path::{Path, PathBuf};

use rlab_app::projects::{self, Request};
use rlab_app::workspace::Workspace;
use tauri::State;

use serde::Serialize;

use crate::engine::Engine;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectChoices {
    /// Recently opened projects, newest first.
    pub recent: Vec<RecentProject>,
    /// Where a new project goes unless the researcher picks another folder.
    pub suggested_folder: String,
}

/// What the new-project page offers. Read once when the page opens: it touches files
/// outside the workspace and never changes while the page is open.
#[tauri::command]
#[specta::specta]
pub async fn project_choices() -> Result<ProjectChoices, String> {
    Ok(ProjectChoices {
        recent: recent_projects(),
        suggested_folder: suggested_folder(),
    })
}

/// Set up a new research project in `folder` and open it.
#[tauri::command]
#[specta::specta]
pub async fn create_project(engine: State<'_, Engine>, folder: String) -> Result<(), String> {
    let folder = new_project_folder(&folder)?;
    engine
        .call(move |workspace| create_in(workspace, folder))
        .await?
}

/// Open `folder` as a project, or set one up there when it has none.
#[tauri::command]
#[specta::specta]
pub async fn open_or_create_project(
    engine: State<'_, Engine>,
    folder: String,
) -> Result<(), String> {
    let folder = expand_home(folder.trim());
    if !folder.is_dir() {
        return Err(format!("{} is not a folder.", folder.display()));
    }
    engine
        .call(move |workspace| {
            let before = workspace.error.clone();
            workspace.handle(projects::request_for(folder));
            super::new_error(workspace, before)
        })
        .await?
}

/// The folder the researcher typed, checked before anything is written.
fn new_project_folder(typed: &str) -> Result<PathBuf, String> {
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
    Ok(folder)
}

fn create_in(workspace: &mut Workspace, folder: PathBuf) -> Result<(), String> {
    let before = workspace.error.clone();
    workspace.handle(Request::Create(folder.clone()));
    super::new_error(workspace, before)?;
    if workspace.root == folder && workspace.has_project() {
        Ok(())
    } else {
        Err(format!(
            "rlab could not set up a project in {}.",
            folder.display()
        ))
    }
}

/// `~` and `~/…` name the home folder, as they do in a terminal.
fn expand_home(typed: &str) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (typed.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home,
        (Some(rest), Some(home)) if rest.starts_with('/') => home.join(&rest[1..]),
        _ => PathBuf::from(typed),
    }
}

/// Where new projects go by default, written the way the researcher would type it.
fn suggested_folder() -> String {
    let parent = projects::default_parent();
    let shown = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|home| {
            parent
                .strip_prefix(&home)
                .ok()
                .map(|rest| Path::new("~").join(rest))
        })
        .unwrap_or(parent);
    format!("{}/", shown.display())
}

fn recent_projects() -> Vec<RecentProject> {
    projects::recent()
        .into_iter()
        .map(|path| RecentProject {
            name: projects::display_name(&path).unwrap_or_else(|_| projects::folder_name(&path)),
            path: path.display().to_string(),
        })
        .collect()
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
        rlab_core::project::scaffold::init(dir.path(), None).unwrap();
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
    fn a_tilde_means_the_home_folder() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        assert_eq!(expand_home("~/research/lpl"), home.join("research/lpl"));
        assert_eq!(expand_home("~"), home);
        assert_eq!(expand_home("/data/x"), PathBuf::from("/data/x"));
        assert_eq!(expand_home("~other/x"), PathBuf::from("~other/x"));
    }

    #[test]
    fn the_suggested_folder_is_written_from_home_and_ends_with_a_slash() {
        let suggested = suggested_folder();
        assert!(suggested.ends_with('/'), "{suggested}");
        assert!(
            suggested.starts_with("~/") || suggested.starts_with('/'),
            "{suggested}"
        );
    }
}
