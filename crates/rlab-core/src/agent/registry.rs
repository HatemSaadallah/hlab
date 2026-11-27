//! Which Claude Code session belongs to which card, kept in
//! `research/.rlab/sessions.json` so a card's conversation can be resumed later.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

pub fn path(root: &Path) -> PathBuf {
    root.join("research").join(".rlab").join("sessions.json")
}

pub fn load(root: &Path) -> Result<BTreeMap<String, String>> {
    let file = path(root);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(source) => return Err(Error::Io { path: file, source }),
    };
    serde_json::from_str(&text).map_err(|source| Error::Trace { line: 0, source })
}

/// The card's session id, creating and saving a new one if it has none.
/// Returns the id and whether it already existed (and so should be resumed).
pub fn session_for(root: &Path, card_id: &str) -> Result<(String, bool)> {
    let mut sessions = load(root)?;
    if let Some(existing) = sessions.get(card_id) {
        return Ok((existing.clone(), true));
    }
    let fresh = uuid::Uuid::new_v4().to_string();
    sessions.insert(card_id.to_string(), fresh.clone());
    let file = path(root);
    let io_error = |source| Error::Io {
        path: file.clone(),
        source,
    };
    std::fs::create_dir_all(file.parent().expect("sessions file has a parent"))
        .map_err(io_error)?;
    let text = serde_json::to_string_pretty(&sessions)
        .map_err(|source| Error::Trace { line: 0, source })?;
    std::fs::write(&file, text).map_err(io_error)?;
    Ok((fresh, false))
}

/// Remove a temporary planning card's session after its draft is promoted.
pub fn forget(root: &Path, card_id: &str) -> Result<()> {
    let mut sessions = load(root)?;
    if sessions.remove(card_id).is_none() {
        return Ok(());
    }
    let file = path(root);
    std::fs::write(
        &file,
        serde_json::to_vec_pretty(&sessions).map_err(|source| Error::Trace { line: 0, source })?,
    )
    .map_err(|source| Error::Io { path: file, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_keeps_its_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let (first, existed) = session_for(dir.path(), "e0001").unwrap();
        assert!(!existed);
        let (again, existed) = session_for(dir.path(), "e0001").unwrap();
        assert!(existed);
        assert_eq!(first, again);
        let (other, _) = session_for(dir.path(), "e0002").unwrap();
        assert_ne!(first, other);
    }

    #[test]
    fn forgotten_planning_sessions_are_not_reused() {
        let dir = tempfile::tempdir().unwrap();
        let (first, _) = session_for(dir.path(), "f0001-draft").unwrap();
        forget(dir.path(), "f0001-draft").unwrap();
        let (second, resumed) = session_for(dir.path(), "f0001-draft").unwrap();
        assert!(!resumed);
        assert_ne!(first, second);
    }
}
