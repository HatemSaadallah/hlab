//! Browsing a target's work folder over ssh: listing a folder and the end of a file.

use rlab_core::compute::files::{self, Entry};
use rlab_core::runs::targets::Target;
use rlab_core::runs::vpn;
use serde::Serialize;

use super::words::say;

/// Lines of a file the preview shows.
pub const PREVIEW_LINES: usize = 40;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub is_folder: bool,
    pub size_bytes: f64,
    /// `YYYY-MM-DD HH:MM` on the server.
    pub modified: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub name: String,
    pub text: String,
    pub lines: u32,
}

/// The ssh login and the full remote path of `path` below the target's work folder.
pub fn remote_path(
    name: &str,
    target: &Target,
    path: &[String],
) -> Result<(String, String), String> {
    let host = target.host(name).map_err(|err| say(&err))?.to_string();
    let mut full = target.workdir.clone().unwrap_or_else(|| ".".to_string());
    for part in path {
        if part.is_empty() || part == "." || part == ".." || part.contains('/') {
            return Err(format!("“{part}” is not a folder or file name."));
        }
        full = format!("{}/{part}", full.trim_end_matches('/'));
    }
    Ok((host, full))
}

fn entry(entry: Entry) -> FileEntry {
    FileEntry {
        name: entry.name,
        is_folder: entry.is_dir,
        size_bytes: entry.size as f64,
        modified: entry.modified,
    }
}

/// List a folder. Blocks on ssh; a closed VPN says so instead of timing out.
pub fn list(name: &str, target: &Target, path: &[String]) -> Result<Vec<FileEntry>, String> {
    let (host, full) = remote_path(name, target, path)?;
    vpn::require(name, target).map_err(|err| say(&err))?;
    let entries = files::list(&host, &full).map_err(|err| say(&err))?;
    Ok(entries.into_iter().map(entry).collect())
}

/// The last lines of a file. Blocks on ssh.
pub fn tail(name: &str, target: &Target, path: &[String]) -> Result<FilePreview, String> {
    let (host, full) = remote_path(name, target, path)?;
    vpn::require(name, target).map_err(|err| say(&err))?;
    let text = files::tail(&host, &full, PREVIEW_LINES).map_err(|err| say(&err))?;
    Ok(FilePreview {
        name: path.last().cloned().unwrap_or_default(),
        text,
        lines: PREVIEW_LINES as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_joined_below_the_work_folder() {
        let target = Target {
            host: Some("me@hpc".into()),
            workdir: Some("/work/me/".into()),
            ..Target::default()
        };
        let path = vec!["runs".to_string(), "r1 out".to_string()];
        let (host, full) = remote_path("hpc", &target, &path).unwrap();
        assert_eq!(
            (host.as_str(), full.as_str()),
            ("me@hpc", "/work/me/runs/r1 out")
        );
    }

    #[test]
    fn without_a_work_folder_the_home_folder_is_listed() {
        let target = Target {
            host: Some("me@hpc".into()),
            ..Target::default()
        };
        assert_eq!(remote_path("hpc", &target, &[]).unwrap().1, ".");
    }

    #[test]
    fn going_up_or_across_folders_is_refused() {
        let target = Target {
            host: Some("me@hpc".into()),
            ..Target::default()
        };
        assert!(remote_path("hpc", &target, &["..".to_string()]).is_err());
        assert!(remote_path("hpc", &target, &["a/b".to_string()]).is_err());
        assert!(
            remote_path("hpc", &Target::default(), &[]).is_err(),
            "no host"
        );
    }
}
