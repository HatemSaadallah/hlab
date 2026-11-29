//! Creating a project in a new folder, and opening a folder as a project (§10, §25).
//!
//! Setting a project up writes Assay's files into the folder and, outside a git repository,
//! makes it one and commits everything in it. That only happens in a folder the
//! researcher asked to create, or after they confirmed the question these commands
//! return. The writes and git run off the workspace thread.

use std::path::{Path, PathBuf};

use rlab_app::projects::{self, Request};
use rlab_app::workspace::Workspace;
use serde::Serialize;
use tauri::State;

use super::folder::{self, SetupQuestion};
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
    /// Where a new project goes unless the researcher picks another folder: the parent
    /// folder and a name to replace.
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

/// Set up a new research project in `folder` and open it. A folder that already holds
/// files is set up only when `confirmed`; otherwise the answer is the question to ask
/// first. `None` means the project is open.
#[tauri::command]
#[specta::specta]
pub async fn create_project(
    engine: State<'_, Engine>,
    folder: String,
    confirmed: bool,
) -> Result<Option<SetupQuestion>, String> {
    let folder = folder::new_project_folder(&folder)?;
    let target = folder.clone();
    let question = super::off_engine(move || {
        let global = rlab_core::project::rules::global_dir();
        folder::set_up(&target, confirmed, global.as_deref())
    })
    .await?;
    if question.is_some() {
        return Ok(question);
    }
    engine
        .call(move |workspace| open_in(workspace, folder))
        .await??;
    Ok(None)
}

/// Open `folder` if it is a project. Any other folder is never set up here: the answer is
/// the question to ask, and `create_project` with `confirmed` does it. `None` means the
/// project is open.
#[tauri::command]
#[specta::specta]
pub async fn open_folder(
    engine: State<'_, Engine>,
    folder: String,
) -> Result<Option<SetupQuestion>, String> {
    let folder = folder::expand_home(folder.trim());
    if !folder.is_dir() {
        return Err(format!("{} is not a folder.", folder.display()));
    }
    if !projects::is_project(&folder) {
        folder::refuse_setup(&folder)?;
        let question = super::off_engine(move || Ok(folder::question(&folder))).await?;
        return Ok(Some(question));
    }
    engine
        .call(move |workspace| open_in(workspace, folder))
        .await??;
    Ok(None)
}

/// Open the project in `folder` in place of the current one. A problem the new project
/// noted while loading (an unreadable card, say) is not a failure: it stays for the
/// window's error bar.
fn open_in(workspace: &mut Workspace, folder: PathBuf) -> Result<(), String> {
    let before = workspace.error.clone();
    workspace.handle(Request::Open(folder.clone()));
    if workspace.root == folder && workspace.project.is_some() {
        return Ok(());
    }
    super::new_error(workspace, before)?;
    Err(format!("Assay could not open {}.", folder.display()))
}

/// Where new projects go by default, written the way the researcher would type it, with
/// a name to replace so the shared parent folder itself is never the project.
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
    format!("{}/{}", shown.display(), folder::PLACEHOLDER_NAME)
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
    use std::sync::Arc;

    use super::*;

    #[test]
    fn opening_a_project_that_notes_a_problem_still_opens_it() {
        let current = tempfile::tempdir().unwrap();
        let mut workspace = Workspace::open(current.path(), Arc::new(|| {}));
        let next = tempfile::tempdir().unwrap();
        rlab_core::project::scaffold::init(next.path(), None).unwrap();
        let card = "---\nid: e0001-lost\nkind: experiment\ntitle: Lost\nplaybook: missing\nstep: work\nstatus: implement\n---\n";
        std::fs::write(next.path().join(".rlab/cards/e0001-lost.md"), card).unwrap();

        assert_eq!(open_in(&mut workspace, next.path().to_path_buf()), Ok(()));

        assert_eq!(workspace.root, next.path());
        let warning = workspace.error.clone().unwrap_or_default();
        assert!(
            warning.contains("missing"),
            "the problem is kept for the error bar: {warning:?}"
        );
    }

    #[test]
    fn opening_a_folder_without_a_project_fails_and_keeps_the_current_one() {
        let current = tempfile::tempdir().unwrap();
        rlab_core::project::scaffold::init(current.path(), None).unwrap();
        let mut workspace = Workspace::open(current.path(), Arc::new(|| {}));
        let other = tempfile::tempdir().unwrap();
        let refused = open_in(&mut workspace, other.path().to_path_buf()).unwrap_err();
        assert!(refused.contains("No research project"), "{refused}");
        assert_eq!(workspace.root, current.path());
    }

    #[test]
    fn the_suggested_folder_names_a_new_folder_inside_the_default_parent() {
        let suggested = suggested_folder();
        assert!(
            suggested.ends_with(&format!("/{}", folder::PLACEHOLDER_NAME)),
            "{suggested}"
        );
        let typed = folder::expand_home(&suggested);
        assert_eq!(typed.parent(), Some(projects::default_parent().as_path()));
    }
}
