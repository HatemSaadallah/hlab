//! File helpers shared by everything that writes project records: atomic writes, so a
//! crash never leaves half a file, and a project lock, so two processes (the studio and
//! an agent's `rlab mcp`) never change the same records at once.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{Error, Result};

fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Write `bytes` to `path` through a uniquely named temporary file and a rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| Error::Config(format!("{} has no parent folder", path.display())))?;
    std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .map_or_else(|| "file".into(), |name| name.to_string_lossy().into_owned());
    let temp = parent.join(format!(".{file_name}.{}.{unique}.tmp", std::process::id()));
    std::fs::write(&temp, bytes).map_err(io_error(&temp))?;
    std::fs::rename(&temp, path).map_err(|source| {
        // The rename failed, so the temporary file is the only thing to clean up; if that
        // also fails, the rename error is still the one worth reporting.
        let _ = std::fs::remove_file(&temp);
        Error::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })?;
    write_atomic(path, &bytes)
}

/// Read JSON from `path`; a missing file is `None`.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let Some(text) = read_optional(path)? else {
        return Ok(None);
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|source| Error::Json {
            path: path.to_path_buf(),
            source,
        })
}

/// Read a text file; a missing file is `None`.
pub fn read_optional(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Remove a file that may already be gone.
pub fn remove_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Create a file only if it does not exist yet. Returns whether it was created.
pub fn create_new(path: &Path, text: &str) -> Result<bool> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            file.write_all(text.as_bytes()).map_err(io_error(path))?;
            Ok(true)
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(source) => Err(Error::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Held while a process changes a project's workflow records; released on drop.
pub struct ProjectLock {
    path: PathBuf,
}

const LOCK_WAIT: Duration = Duration::from_secs(10);
/// A lock older than this belongs to a process that died without releasing it.
const STALE_LOCK: Duration = Duration::from_secs(120);

impl ProjectLock {
    pub fn acquire(root: &Path) -> Result<ProjectLock> {
        let path = root.join("research/.rlab/lock");
        let started = Instant::now();
        loop {
            if create_new(&path, &std::process::id().to_string())? {
                return Ok(ProjectLock { path });
            }
            if is_stale(&path) {
                remove_if_present(&path)?;
                continue;
            }
            if started.elapsed() > LOCK_WAIT {
                return Err(Error::Config(format!(
                    "another rlab process is changing this project ({} is held); try again",
                    path.display()
                )));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn is_stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age > STALE_LOCK)
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        // Nothing useful can be done if the lock file is already gone or unremovable;
        // a leftover lock is treated as stale after STALE_LOCK.
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_the_file_and_leaves_no_temporary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(std::fs::read_dir(dir.path().join("a")).unwrap().count(), 1);
    }

    #[test]
    fn create_new_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("card.md");
        assert!(create_new(&path, "first").unwrap());
        assert!(!create_new(&path, "second").unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
    }

    #[test]
    fn project_lock_is_exclusive_and_released_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let lock = ProjectLock::acquire(dir.path()).unwrap();
        assert!(dir.path().join("research/.rlab/lock").exists());
        drop(lock);
        assert!(!dir.path().join("research/.rlab/lock").exists());
        assert!(ProjectLock::acquire(dir.path()).is_ok());
    }
}
