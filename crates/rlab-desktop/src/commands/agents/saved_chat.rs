//! A conversation saved in a card's trace, shown while its agent has no live session.
//! A trace holds a card's whole history, so reading and replaying it is slow: it happens
//! off the workspace thread, and the replay is kept until the file changes. Screens fetch
//! again several times a second while any agent streams.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use rlab_app::agents::live::{ChatItem, LiveSession};
use rlab_core::project::trace;

use super::chat_items::{ChatEntry, chat_entries_from_items};

/// Which version of a trace file a replay was made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

struct Replayed {
    stamp: Stamp,
    items: Arc<Vec<ChatItem>>,
}

static REPLAYED: LazyLock<Mutex<HashMap<PathBuf, Replayed>>> = LazyLock::new(Mutex::default);

fn cannot_read(err: impl std::fmt::Display) -> String {
    format!("The saved conversation could not be read: {err}")
}

/// The conversation saved at `path`; empty while nothing has been saved yet.
fn saved_items(path: &Path) -> Result<Arc<Vec<ChatItem>>, String> {
    let stamp = match std::fs::metadata(path) {
        Ok(meta) => Stamp {
            len: meta.len(),
            modified: meta.modified().ok(),
        },
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Arc::default()),
        Err(err) => return Err(cannot_read(err)),
    };
    let replayed = REPLAYED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = replayed.get(path).filter(|known| known.stamp == stamp) {
        return Ok(known.items.clone());
    }
    drop(replayed);
    let events = trace::read(path).map_err(cannot_read)?;
    let items = Arc::new(LiveSession::replay_items(&events));
    let fresh = Replayed {
        stamp,
        items: items.clone(),
    };
    REPLAYED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_path_buf(), fresh);
    Ok(items)
}

/// A saved conversation a view still has to show, found on the workspace thread and
/// read after it.
#[derive(Debug, Clone)]
pub struct SavedChat {
    pub path: PathBuf,
    /// Show only the last this many items.
    pub limit: Option<usize>,
}

/// What a view shows of a saved conversation.
#[derive(Debug, Default)]
pub struct SavedEntries {
    pub entries: Vec<ChatEntry>,
    pub earlier: u32,
    pub error: Option<String>,
}

impl SavedChat {
    pub fn load(&self) -> SavedEntries {
        match saved_items(&self.path) {
            Ok(items) => {
                let (entries, earlier) = chat_entries_from_items(&items, self.limit);
                SavedEntries {
                    entries,
                    earlier,
                    error: None,
                }
            }
            Err(error) => SavedEntries {
                error: Some(error),
                ..SavedEntries::default()
            },
        }
    }
}

/// Run `work` on a blocking thread, away from the workspace and the window.
pub async fn off_the_workspace<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("Reading the saved conversation stopped unexpectedly: {err}"))
}

#[cfg(test)]
mod tests {
    use rlab_core::project::trace::{Role, TraceEvent, TraceKind};

    use super::*;

    fn said(path: &Path, text: &str) {
        let event = TraceEvent::now(
            "e1",
            "work",
            TraceKind::Message {
                session: "s1".into(),
                uuid: String::new(),
                role: Role::Agent,
                summary: text.into(),
                text: Some(text.into()),
            },
        );
        trace::append(path, &event).unwrap();
    }

    fn texts(saved: &SavedEntries) -> Vec<String> {
        saved
            .entries
            .iter()
            .filter_map(|entry| match entry {
                ChatEntry::Agent { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn nothing_saved_yet_is_an_empty_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let saved = SavedChat {
            path: dir.path().join("e1.jsonl"),
            limit: None,
        }
        .load();
        assert!(saved.entries.is_empty());
        assert_eq!(saved.error, None);
    }

    #[test]
    fn what_is_saved_later_shows_on_the_next_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("e1.jsonl");
        said(&path, "First");
        let chat = SavedChat {
            path: path.clone(),
            limit: None,
        };
        assert_eq!(texts(&chat.load()), ["First"]);
        said(&path, "Second");
        assert_eq!(texts(&chat.load()), ["First", "Second"]);
    }

    #[test]
    fn only_the_latest_items_are_shown_when_limited() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("e1.jsonl");
        for text in ["One", "Two", "Three"] {
            said(&path, text);
        }
        let saved = SavedChat {
            path,
            limit: Some(2),
        }
        .load();
        assert_eq!(texts(&saved), ["Two", "Three"]);
        assert_eq!(saved.earlier, 1);
    }

    #[test]
    fn a_broken_trace_is_reported_rather_than_shown_as_no_activity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("e1.jsonl");
        std::fs::write(&path, "{not json\n").unwrap();
        let saved = SavedChat { path, limit: None }.load();
        assert!(saved.entries.is_empty());
        let error = saved.error.unwrap();
        assert!(error.starts_with("The saved conversation could not be read"));
    }
}
