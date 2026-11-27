//! Which Claude Code session belongs to which card, kept in
//! `research/.rlab/sessions.json` so a card's conversation can be resumed later.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

pub fn path(root: &Path) -> PathBuf {
    root.join("research").join(".rlab").join("sessions.json")
}

/// Key under which a Codex thread id is stored in `sessions.json`.
pub fn codex_key(agent_id: &str) -> String {
    format!("codex/{agent_id}")
}

/// Key under which an Antigravity (AGY) session id is stored in `sessions.json`.
pub fn agy_key(agent_id: &str) -> String {
    format!("agy/{agent_id}")
}

pub fn load(root: &Path) -> Result<BTreeMap<String, String>> {
    let file = path(root);
    let Some(text) = crate::util::fs::read_optional(&file)? else {
        return Ok(BTreeMap::new());
    };
    serde_json::from_str(&text).map_err(|source| Error::Trace { line: 0, source })
}

fn save(root: &Path, sessions: &BTreeMap<String, String>) -> Result<()> {
    let file = path(root);
    let text = serde_json::to_string_pretty(sessions)
        .map_err(|source| Error::Trace { line: 0, source })?;
    crate::util::fs::write_atomic(&file, text)
}

/// The card's Claude session id, creating and saving a new one if it has none.
/// Returns the id and whether it already existed (and so should be resumed).
pub fn session_for(root: &Path, card_id: &str) -> Result<(String, bool)> {
    let mut sessions = load(root)?;
    if let Some(existing) = sessions.get(card_id) {
        return Ok((existing.clone(), true));
    }
    let fresh = uuid::Uuid::new_v4().to_string();
    sessions.insert(card_id.to_string(), fresh.clone());
    save(root, &sessions)?;
    Ok((fresh, false))
}

/// The card's saved Codex thread id, if a Codex session has already been started for it.
pub fn codex_thread(root: &Path, agent_id: &str) -> Result<Option<String>> {
    let sessions = load(root)?;
    Ok(sessions.get(&codex_key(agent_id)).cloned())
}

/// Record the Codex thread id returned by `thread/start` so future starts resume it.
pub fn save_codex_thread(root: &Path, agent_id: &str, thread_id: &str) -> Result<()> {
    let mut sessions = load(root)?;
    sessions.insert(codex_key(agent_id), thread_id.to_string());
    save(root, &sessions)
}

/// The card's saved AGY session id, if an AGY session has already been started for it.
pub fn agy_session(root: &Path, agent_id: &str) -> Result<Option<String>> {
    let sessions = load(root)?;
    Ok(sessions.get(&agy_key(agent_id)).cloned())
}

/// Record the AGY session id returned by `session/new` so future starts resume it.
pub fn save_agy_session(root: &Path, agent_id: &str, session_id: &str) -> Result<()> {
    let mut sessions = load(root)?;
    sessions.insert(agy_key(agent_id), session_id.to_string());
    save(root, &sessions)
}

/// Whether any backend (Claude, Codex or AGY) already has a saved session for `agent_id`.
pub fn has_saved_session(root: &Path, agent_id: &str) -> Result<bool> {
    let sessions = load(root)?;
    Ok(sessions.contains_key(agent_id)
        || sessions.contains_key(&codex_key(agent_id))
        || sessions.contains_key(&agy_key(agent_id)))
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
    fn codex_thread_ids_are_stored_under_codex_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let (claude_id, _) = session_for(dir.path(), "e0001").unwrap();
        assert_eq!(codex_thread(dir.path(), "e0001").unwrap(), None);

        save_codex_thread(dir.path(), "e0001", "thr_123").unwrap();
        assert_eq!(
            codex_thread(dir.path(), "e0001").unwrap().as_deref(),
            Some("thr_123")
        );
        let all = load(dir.path()).unwrap();
        assert_eq!(all.get("e0001").map(String::as_str), Some(claude_id.as_str()));
        assert_eq!(all.get("codex/e0001").map(String::as_str), Some("thr_123"));
    }

    #[test]
    fn agy_session_ids_are_stored_under_agy_prefix() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(agy_session(dir.path(), "e0001").unwrap(), None);
        save_agy_session(dir.path(), "e0001", "conv_abc").unwrap();
        assert_eq!(
            agy_session(dir.path(), "e0001").unwrap().as_deref(),
            Some("conv_abc")
        );
        let all = load(dir.path()).unwrap();
        assert_eq!(all.get("agy/e0001").map(String::as_str), Some("conv_abc"));
    }

    #[test]
    fn has_saved_session_checks_all_backends() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!has_saved_session(dir.path(), "e0001").unwrap());
        save_codex_thread(dir.path(), "e0001", "thr_1").unwrap();
        assert!(has_saved_session(dir.path(), "e0001").unwrap());
        assert!(!has_saved_session(dir.path(), "e0002").unwrap());
        save_agy_session(dir.path(), "e0002", "agy_1").unwrap();
        assert!(has_saved_session(dir.path(), "e0002").unwrap());
        let _ = session_for(dir.path(), "e0003").unwrap();
        assert!(has_saved_session(dir.path(), "e0003").unwrap());
    }
}
