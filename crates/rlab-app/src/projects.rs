//! Projects on disk: which folders are projects, recently opened ones, and the
//! desktop folder picker.

use std::path::{Path, PathBuf};
use std::process::Command;

const RECENT_LIMIT: usize = 10;

/// What the researcher asked for: open an existing project or create one.
pub enum Request {
    Open(PathBuf),
    Create(PathBuf),
}

fn recent_path() -> Option<PathBuf> {
    rlab_core::project::rules::global_dir()
        .and_then(|rules| rules.parent().map(|dir| dir.join("recent.json")))
}

pub fn is_project(path: &Path) -> bool {
    path.join("research").is_dir()
}

/// Recently opened projects, newest first, keeping only folders that still exist.
pub fn recent() -> Vec<PathBuf> {
    let Some(text) = recent_path().and_then(|path| std::fs::read_to_string(path).ok()) else {
        return Vec::new();
    };
    let paths: Vec<PathBuf> = serde_json::from_str(&text).unwrap_or_default();
    paths.into_iter().filter(|path| is_project(path)).collect()
}

/// Put `root` first in the recent list.
pub fn remember(root: &Path) -> Result<(), String> {
    let Some(path) = recent_path() else {
        return Ok(());
    };
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut paths = recent();
    paths.retain(|known| known != &root);
    paths.insert(0, root);
    paths.truncate(RECENT_LIMIT);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let text = serde_json::to_string_pretty(&paths).map_err(|err| err.to_string())?;
    std::fs::write(&path, text).map_err(|err| err.to_string())
}

/// Ask for a folder with the desktop's picker (zenity); `None` if cancelled or missing.
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    let output = Command::new("zenity")
        .args(["--file-selection", "--directory", "--title", title])
        .output()
        .ok()?;
    let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !chosen.is_empty()).then(|| PathBuf::from(chosen))
}

/// Ask the desktop picker for one or more files. Cancellation returns `None`;
/// picker failures are returned so the caller can show them to the researcher.
pub fn pick_files(title: &str) -> Result<Option<Vec<PathBuf>>, String> {
    let output = Command::new("zenity")
        .args(["--file-selection", "--multiple", "--title", title])
        .output()
        .map_err(|err| format!("Could not open the file picker: {err}"))?;
    if output.status.success() {
        let paths = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .collect::<Vec<_>>();
        return Ok((!paths.is_empty()).then_some(paths));
    }
    if output.status.code() == Some(1) {
        return Ok(None);
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    Err(if detail.trim().is_empty() {
        format!("The file picker exited with {}.", output.status)
    } else {
        format!("The file picker failed: {}", detail.trim())
    })
}

/// A folder chosen with the picker: open it if it is a project, otherwise set it up.
pub fn open_with_picker() -> Option<Request> {
    let folder = pick_folder("Open a research project")?;
    Some(if is_project(&folder) {
        Request::Open(folder)
    } else {
        Request::Create(folder)
    })
}

pub fn default_parent() -> PathBuf {
    std::env::var_os("HOME").map_or_else(
        || PathBuf::from("."),
        |home| PathBuf::from(home).join("research"),
    )
}

/// The project name configured in `research/rlab.toml`, or its folder name.
pub fn display_name(path: &Path) -> Result<String, String> {
    rlab_core::project::settings::project_name(path)
        .map(|name| name.unwrap_or_else(|| folder_name(path)))
        .map_err(|error| error.to_string())
}

pub fn folder_name(path: &Path) -> String {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
