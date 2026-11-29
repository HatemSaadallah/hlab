//! Which files changed while an agent's shell command ran. Assay sees what an agent's
//! file tools write, but not what `cat > file`, a script or `uv add` writes; asking git
//! for changed files touched since the command started fills that gap.

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use super::git;
use crate::error::Result;

/// Slack for file-system timestamp granularity and clock rounding.
const SLACK_MS: u64 = 1000;

/// Project-relative paths git reports as changed or new (not ignored, not removed) and
/// modified at or after `since_ms` (Unix milliseconds). Assay's own records are left out.
pub fn changed_since(root: &Path, since_ms: u64) -> Result<Vec<String>> {
    let status = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
        ],
    )?;
    let threshold = UNIX_EPOCH + Duration::from_millis(since_ms.saturating_sub(SLACK_MS));
    let mut changed = Vec::new();
    for entry in status.split('\0').filter(|entry| entry.len() > 3) {
        let path = &entry[3..];
        if path.starts_with(".rlab/") || path.starts_with(".git/") {
            continue;
        }
        // A removed file has no time to compare; the agent's commit picks up removals
        // only of files it names.
        let Ok(metadata) = std::fs::symlink_metadata(root.join(path)) else {
            continue;
        };
        let modified = metadata
            .modified()
            .map_err(crate::error::Error::io(&root.join(path)))?;
        if modified >= threshold {
            changed.push(path.to_string());
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    }

    #[test]
    fn only_files_touched_since_the_command_started_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]).unwrap();
        std::fs::write(root.join(".gitignore"), "data/\n").unwrap();
        std::fs::write(root.join("old.py"), "before").unwrap();
        // Pretend old.py was last written an hour ago.
        let hour_ago = SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(root.join("old.py"))
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();
        std::fs::File::options()
            .write(true)
            .open(root.join(".gitignore"))
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();
        let started = now_ms();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(root.join("tests/test_new.py"), "new").unwrap();
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::write(root.join("data/big.bin"), "ignored").unwrap();
        std::fs::create_dir_all(root.join(".rlab/traces")).unwrap();
        std::fs::write(root.join(".rlab/traces/x.jsonl"), "{}").unwrap();
        assert_eq!(changed_since(root, started).unwrap(), ["tests/test_new.py"]);
    }
}
