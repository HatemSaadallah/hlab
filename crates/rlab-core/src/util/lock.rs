//! The project lock: held while a process changes a project's workflow records, so the
//! studio and an agent's `rlab mcp` never change them at the same time.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::fs::{create_new, remove_if_present};
use crate::error::{Error, Result};

/// Held while a process changes a project's workflow records; released on drop.
pub struct ProjectLock {
    path: PathBuf,
}

const LOCK_WAIT: Duration = Duration::from_secs(10);
/// A lock older than this belongs to a process that died without releasing it.
const STALE_LOCK: Duration = Duration::from_secs(120);

impl ProjectLock {
    pub fn acquire(root: &Path) -> Result<ProjectLock> {
        let path = crate::project::layout::lock_path(root);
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
                    "another Assay process is changing this project ({} is held); try again",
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
    fn project_lock_is_exclusive_and_released_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let lock = ProjectLock::acquire(dir.path()).unwrap();
        assert!(crate::project::layout::lock_path(dir.path()).exists());
        drop(lock);
        assert!(!crate::project::layout::lock_path(dir.path()).exists());
        assert!(ProjectLock::acquire(dir.path()).is_ok());
    }
}
