//! Browsing a remote target's files over ssh (listing a folder, the end of a file) and
//! cancelling a Slurm job, which is the one action here that changes anything.

use super::{quote, ssh};
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// `YYYY-MM-DD HH:MM`.
    pub modified: String,
}

/// The entries of `path` on `host`, folders first, then by name.
pub fn list(host: &str, path: &str) -> Result<Vec<Entry>> {
    let script = format!(
        "cd {} && ls -la --time-style=+%Y-%m-%d_%H:%M .",
        quote(path)
    );
    let mut entries: Vec<Entry> = ssh(host, &script)?.lines().filter_map(entry).collect();
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(entries)
}

/// One `ls -la` line: mode, links, owner, group, size, date_time, name (may hold spaces).
fn entry(line: &str) -> Option<Entry> {
    let mut parts = line.split_whitespace();
    let mode = parts.next()?;
    let (_, _, _) = (parts.next()?, parts.next()?, parts.next()?);
    let size = parts.next()?.parse().ok()?;
    let modified = parts.next()?.replace('_', " ");
    let name = parts.collect::<Vec<_>>().join(" ");
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    let name = name.split(" -> ").next().unwrap_or(&name).to_string();
    Some(Entry {
        name,
        is_dir: mode.starts_with('d'),
        size,
        modified,
    })
}

/// The last `lines` lines of `path` on `host`.
pub fn tail(host: &str, path: &str, lines: usize) -> Result<String> {
    ssh(host, &format!("tail -n {lines} -- {}", quote(path)))
}

/// Cancel Slurm job `id` (digits, optionally `_index`), as the target's account.
pub fn cancel_job(host: &str, id: &str) -> Result<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return Err(Error::Config(format!("`{id}` is not a Slurm job id")));
    }
    ssh(host, &format!("scancel {id}")).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ls_lines_become_entries() {
        let dir = entry("drwxrwxr-x 13 me grp 16 2026-11-28_15:02 neuroscience_project").unwrap();
        assert!(dir.is_dir);
        assert_eq!(dir.modified, "2026-11-28 15:02");
        let file = entry("-rw-r--r-- 1 me grp 12288 2026-11-28_16:05 slurm 797420.out").unwrap();
        assert_eq!(
            (file.name.as_str(), file.size, file.is_dir),
            ("slurm 797420.out", 12288, false)
        );
        assert!(entry("total 2").is_none());
        assert!(entry("drwxr-xr-x 3 me grp 1 2026-11-28_15:00 .").is_none());
    }

    #[test]
    fn only_job_ids_can_be_cancelled() {
        assert!(cancel_job("host", "797420; rm -rf ~").is_err());
    }
}
