//! Opening a file the app shows: in VS Code or Cursor when installed, in the system's
//! default app, or by showing it in its folder. The last choice is remembered in the
//! researcher's personal settings and offered first next time.

use std::path::{Path, PathBuf};

use rlab_core::project::settings::{self, FileOpener};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum OpenWith {
    VsCode,
    Cursor,
    DefaultApp,
    /// Show the file in its folder.
    Folder,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FileOpeners {
    /// Installed editors first, then the default app and the folder.
    pub available: Vec<OpenWith>,
    /// The one "Open in" uses: the last choice, when it is still installed.
    pub preferred: OpenWith,
}

/// How to start an editor that is installed.
#[derive(Debug, Clone, PartialEq)]
enum Launch {
    Program(PathBuf),
    /// A macOS app bundle, started with `open -a`.
    MacApp(&'static str),
}

/// Program names on PATH and the macOS app name, per editor.
fn editor_names(editor: OpenWith) -> Option<(&'static [&'static str], &'static str)> {
    match editor {
        OpenWith::VsCode => Some((&["code", "code.cmd"], "Visual Studio Code")),
        OpenWith::Cursor => Some((&["cursor", "cursor.cmd"], "Cursor")),
        OpenWith::DefaultApp | OpenWith::Folder => None,
    }
}

/// The first of `names` found in the folders of `path_list` (a PATH value).
fn find_program(path_list: &std::ffi::OsStr, names: &[&str]) -> Option<PathBuf> {
    std::env::split_paths(path_list)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| candidate.is_file())
}

fn mac_app_installed(app: &str) -> bool {
    let bundle = format!("{app}.app");
    let home_apps = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications"));
    [Some(PathBuf::from("/Applications")), home_apps]
        .into_iter()
        .flatten()
        .any(|dir| dir.join(&bundle).is_dir())
}

fn launch_for(editor: OpenWith) -> Option<Launch> {
    let (names, mac_app) = editor_names(editor)?;
    let path_list = std::env::var_os("PATH").unwrap_or_default();
    if let Some(program) = find_program(&path_list, names) {
        return Some(Launch::Program(program));
    }
    (cfg!(target_os = "macos") && mac_app_installed(mac_app)).then_some(Launch::MacApp(mac_app))
}

/// The choices on offer, given which editors are installed and the saved preference.
fn openers(installed: &[OpenWith], saved: FileOpener) -> FileOpeners {
    let mut available = installed.to_vec();
    available.extend([OpenWith::DefaultApp, OpenWith::Folder]);
    let wanted = match saved {
        FileOpener::VsCode => OpenWith::VsCode,
        FileOpener::Cursor => OpenWith::Cursor,
        FileOpener::DefaultApp => OpenWith::DefaultApp,
    };
    let preferred = if available.contains(&wanted) {
        wanted
    } else {
        available[0]
    };
    FileOpeners {
        available,
        preferred,
    }
}

fn installed_editors() -> Vec<OpenWith> {
    [OpenWith::VsCode, OpenWith::Cursor]
        .into_iter()
        .filter(|editor| launch_for(*editor).is_some())
        .collect()
}

/// What can open files on this computer, and which one comes first.
#[tauri::command]
#[specta::specta]
pub async fn file_openers() -> Result<FileOpeners, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let saved = settings::prefs_path()
            .map(|path| crate::commands::settings::prefs::read_from(&path))
            .transpose()?
            .map(|prefs| prefs.file_opener)
            .unwrap_or_default();
        Ok(openers(&installed_editors(), saved))
    })
    .await
    .map_err(|err| format!("Looking for editors stopped unexpectedly: {err}"))?
}

/// Open `path` with `how`, and remember the choice (showing the folder is not one).
#[tauri::command]
#[specta::specta]
pub async fn open_file(app: AppHandle, path: String, how: OpenWith) -> Result<(), String> {
    let file = PathBuf::from(&path);
    if !file.is_file() {
        return Err(format!("{path} is not on this computer any more."));
    }
    match how {
        OpenWith::DefaultApp => app
            .opener()
            .open_path(&path, None::<&str>)
            .map_err(|err| format!("The default app could not open {path}: {err}"))?,
        OpenWith::Folder => app
            .opener()
            .reveal_item_in_dir(&file)
            .map_err(|err| format!("Could not show {path} in its folder: {err}"))?,
        OpenWith::VsCode | OpenWith::Cursor => open_in_editor(&file, how)?,
    }
    let remembered = match how {
        OpenWith::VsCode => FileOpener::VsCode,
        OpenWith::Cursor => FileOpener::Cursor,
        OpenWith::DefaultApp => FileOpener::DefaultApp,
        OpenWith::Folder => return Ok(()),
    };
    tauri::async_runtime::spawn_blocking(move || remember(remembered))
        .await
        .map_err(|err| format!("Saving the editor choice stopped unexpectedly: {err}"))?
}

fn open_in_editor(file: &Path, editor: OpenWith) -> Result<(), String> {
    let name = if editor == OpenWith::Cursor {
        "Cursor"
    } else {
        "VS Code"
    };
    let mut command = match launch_for(editor) {
        Some(Launch::Program(program)) => {
            let mut command = std::process::Command::new(program);
            command.arg(file);
            command
        }
        Some(Launch::MacApp(app)) => {
            let mut command = std::process::Command::new("open");
            command.args(["-a", app]).arg(file);
            command
        }
        None => return Err(format!("{name} is not installed on this computer.")),
    };
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("{name} could not be started: {err}"))
}

fn remember(opener: FileOpener) -> Result<(), String> {
    let path =
        settings::prefs_path().ok_or("Assay cannot find your home folder to save settings in.")?;
    let mut prefs = crate::commands::settings::prefs::read_from(&path)?;
    if prefs.file_opener == opener {
        return Ok(());
    }
    prefs.file_opener = opener;
    settings::save_prefs_to(&path, &prefs).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_found_in_the_first_folder_of_path_that_has_it() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        std::fs::write(second.path().join("cursor"), "").unwrap();
        let path_list = std::env::join_paths([first.path(), second.path()]).unwrap();
        assert_eq!(
            find_program(&path_list, &["cursor"]),
            Some(second.path().join("cursor"))
        );
        assert_eq!(find_program(&path_list, &["code"]), None);
    }

    #[test]
    fn the_saved_choice_comes_first_while_it_is_installed() {
        let both = openers(&[OpenWith::VsCode, OpenWith::Cursor], FileOpener::Cursor);
        assert_eq!(both.preferred, OpenWith::Cursor);
        assert_eq!(
            both.available,
            [
                OpenWith::VsCode,
                OpenWith::Cursor,
                OpenWith::DefaultApp,
                OpenWith::Folder
            ]
        );
    }

    #[test]
    fn an_editor_that_is_gone_gives_way_to_what_is_installed() {
        assert_eq!(
            openers(&[OpenWith::VsCode], FileOpener::Cursor).preferred,
            OpenWith::VsCode
        );
        assert_eq!(
            openers(&[], FileOpener::VsCode).preferred,
            OpenWith::DefaultApp
        );
    }
}
