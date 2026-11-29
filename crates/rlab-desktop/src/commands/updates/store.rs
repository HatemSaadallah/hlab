//! Update files in the app's cache folder: `updates/<version>/<download>` and
//! `updates/installed.json`, which tells the next start that it is the new version.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MARKER: &str = "installed.json";

#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    version: String,
}

/// Where downloads for `version` go.
pub fn version_dir(updates: &Path, version: &str) -> PathBuf {
    updates.join(version)
}

/// Write a download in one step: into a partial file first, renamed when complete.
pub fn save_download(dir: &Path, file_name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|err| cannot("create", dir, err))?;
    let partial = dir.join(format!("{file_name}.part"));
    let file = dir.join(file_name);
    std::fs::write(&partial, bytes).map_err(|err| cannot("save", &partial, err))?;
    std::fs::rename(&partial, &file).map_err(|err| cannot("save", &file, err))?;
    Ok(file)
}

/// Remember that `version` is being installed.
pub fn mark_installed(updates: &Path, version: &str) -> Result<(), String> {
    std::fs::create_dir_all(updates).map_err(|err| cannot("create", updates, err))?;
    let marker = Marker {
        version: version.to_string(),
    };
    let text = serde_json::to_string(&marker).map_err(|err| err.to_string())?;
    let path = updates.join(MARKER);
    std::fs::write(&path, text).map_err(|err| cannot("write", &path, err))
}

/// The version an update installed, when that is the version now running. The marker is
/// read once: a failed install's marker names another version and is dropped too.
pub fn take_installed(updates: &Path, current: &str) -> Option<String> {
    let path = updates.join(MARKER);
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let marker: Marker = serde_json::from_str(&text).ok()?;
    let same =
        super::version::parse(&marker.version).ok()? == super::version::parse(current).ok()?;
    same.then_some(marker.version)
}

/// Drop downloads of versions that are not newer than the one running.
pub fn prune(updates: &Path, current: &str) {
    let Ok(entries) = std::fs::read_dir(updates) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let newer = super::version::is_newer(current, &name).unwrap_or(false);
        if path.is_dir() && !newer {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn cannot(action: &str, path: &Path, err: std::io::Error) -> String {
    format!("Cannot {action} {}: {err}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_download_leaves_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = version_dir(dir.path(), "0.4.0");
        let file = save_download(&folder, "rlab.AppImage", b"new").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert!(!folder.join("rlab.AppImage.part").exists());
    }

    #[test]
    fn the_next_start_learns_it_was_updated_once() {
        let dir = tempfile::tempdir().unwrap();
        mark_installed(dir.path(), "0.4.0").unwrap();
        assert_eq!(
            take_installed(dir.path(), "0.4.0").as_deref(),
            Some("0.4.0")
        );
        assert_eq!(take_installed(dir.path(), "0.4.0"), None);
    }

    #[test]
    fn a_marker_for_another_version_means_the_install_did_not_happen() {
        let dir = tempfile::tempdir().unwrap();
        mark_installed(dir.path(), "0.4.0").unwrap();
        assert_eq!(take_installed(dir.path(), "0.3.0"), None);
        assert!(!dir.path().join(MARKER).exists());
    }

    #[test]
    fn pruning_keeps_only_downloads_of_newer_versions() {
        let dir = tempfile::tempdir().unwrap();
        for version in ["0.3.0", "0.4.0", "0.5.0"] {
            std::fs::create_dir_all(dir.path().join(version)).unwrap();
        }
        std::fs::create_dir_all(dir.path().join(".unpacking")).unwrap();
        prune(dir.path(), "0.4.0");
        assert!(!dir.path().join("0.3.0").exists());
        assert!(!dir.path().join("0.4.0").exists());
        assert!(!dir.path().join(".unpacking").exists());
        assert!(dir.path().join("0.5.0").exists());
    }
}
