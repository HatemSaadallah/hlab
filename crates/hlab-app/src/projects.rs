//! Projects on disk: which folders are projects, recently opened ones, and the
//! desktop folder picker.

use std::path::{Path, PathBuf};

const RECENT_LIMIT: usize = 10;

/// What the researcher asked for: open an existing project or create one.
pub enum Request {
    Open(PathBuf),
    Create(PathBuf),
}

fn recent_path() -> Option<PathBuf> {
    hlab_core::project::rules::global_dir()
        .and_then(|rules| rules.parent().map(|dir| dir.join("recent.json")))
}

pub fn is_project(path: &Path) -> bool {
    hlab_core::project::layout::is_project(path)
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

/// Open `folder` if it is a project, otherwise set one up there.
pub fn request_for(folder: PathBuf) -> Request {
    if is_project(&folder) {
        Request::Open(folder)
    } else {
        Request::Create(folder)
    }
}

pub fn default_parent() -> PathBuf {
    std::env::var_os("HOME").map_or_else(
        || PathBuf::from("."),
        |home| PathBuf::from(home).join("research"),
    )
}

/// The project name configured in `research/hlab.toml`, or its folder name.
pub fn display_name(path: &Path) -> Result<String, String> {
    hlab_core::project::settings::project_name(path)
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
