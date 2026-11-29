//! The settings the footer shows, read once and kept until the project's settings file
//! changes. The screens ask for the footer after every engine change (every second
//! while agents work), so reading and parsing the TOML each time would be wasted work;
//! checking the file's size and modification time is enough to notice an edit from
//! anywhere (the settings dialog, a text editor, the CLI). Saves made here also drop the
//! cache, in case they land within the file system's timestamp resolution.
//!
//! The checker's and AGY's default models come from those tools' own config files,
//! which change rarely and outside Assay, so they are simply read again after a while.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use rlab_core::checker::config::{ProjectChecks, effective_agy_model};
use rlab_core::project::layout::config_path;
use rlab_core::project::settings::{self, AgentSettings};

use super::checker::CheckerSummary;

/// Everything the footer reads from settings files.
#[derive(Debug, Clone, Default)]
pub struct SettingsSnapshot {
    pub agents: Option<AgentSettings>,
    /// Why the project settings could not be read.
    pub error: Option<String>,
    pub checker: CheckerSummary,
    /// AGY's own default model, from its settings file.
    pub agy_default: Option<String>,
}

impl SettingsSnapshot {
    pub fn read(root: &Path) -> SettingsSnapshot {
        let agents = settings::load(root);
        let checks = ProjectChecks::load(root);
        let error = match (&agents, &checks) {
            (Err(err), _) | (_, Err(err)) => Some(err.to_string()),
            _ => None,
        };
        let checks = checks.ok();
        SettingsSnapshot {
            agents: agents.ok(),
            checker: CheckerSummary::read(checks.as_ref()),
            error,
            agy_default: effective_agy_model(),
        }
    }
}

/// A file's size and modification time, or `None` when it does not exist.
type Stamp = Option<(u64, SystemTime)>;

/// How long the backends' own default models are trusted before they are read again.
const BACKEND_DEFAULTS_AGE: Duration = Duration::from_secs(30);

struct Entry {
    stamp: Stamp,
    read_at: Instant,
    snapshot: Arc<SettingsSnapshot>,
}

impl Entry {
    fn fresh_for(&self, stamp: &Stamp) -> bool {
        self.stamp == *stamp && self.read_at.elapsed() < BACKEND_DEFAULTS_AGE
    }
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Entry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Entry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stamp(path: &Path) -> Stamp {
    let metadata = std::fs::metadata(path).ok()?;
    let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    Some((metadata.len(), modified))
}

/// The settings for `root`, read again only when its settings file changed (or the
/// backend defaults are due for another look).
pub fn current(root: &Path) -> Arc<SettingsSnapshot> {
    let stamp = stamp(&config_path(root));
    // A panic elsewhere while holding the lock leaves the cache as it was; it is still a
    // valid cache.
    let mut entries = cache().lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = entries.get(root)
        && entry.fresh_for(&stamp)
    {
        return entry.snapshot.clone();
    }
    let snapshot = Arc::new(SettingsSnapshot::read(root));
    entries.insert(
        root.to_path_buf(),
        Entry {
            stamp,
            read_at: Instant::now(),
            snapshot: snapshot.clone(),
        },
    );
    snapshot
}

/// Read `root`'s settings again on the next request (after a save made here).
pub fn invalidate_root(root: &Path) {
    cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(root);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cache is one process-wide slot, so its tests take turns.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn write_config(root: &Path, text: &str) {
        std::fs::create_dir_all(root.join(".rlab")).unwrap();
        std::fs::write(root.join(".rlab/rlab.toml"), text).unwrap();
    }

    #[test]
    fn an_edited_settings_file_is_read_again() {
        let _turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), "[agents]\nruns_on = \"claude\"\n");
        let first = current(dir.path());
        assert!(Arc::ptr_eq(&first, &current(dir.path())));
        write_config(
            dir.path(),
            "[agents]\nruns_on = \"codex\"\nmax_sessions = 3\n",
        );
        let second = current(dir.path());
        assert_eq!(second.agents.as_ref().unwrap().max_sessions, 3);
    }

    #[test]
    fn invalidating_reads_again_even_when_the_files_look_the_same() {
        let _turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let first = current(dir.path());
        invalidate_root(dir.path());
        assert!(!Arc::ptr_eq(&first, &current(dir.path())));
    }

    #[test]
    fn a_broken_settings_file_is_reported_not_replaced_with_defaults() {
        let _turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), "[agents\n");
        let snapshot = current(dir.path());
        assert!(snapshot.error.is_some());
        assert!(snapshot.agents.is_none());
        assert_eq!(snapshot.checker.enabled, None);
    }
}
