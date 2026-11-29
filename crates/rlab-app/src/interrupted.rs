//! Remembering which agents were working, so that work cut off by closing Assay can be
//! resumed when it opens again. The record is `research/.rlab/working.json` (not
//! committed); it is left alone until the researcher resumes or dismisses it, so
//! closing Assay twice loses nothing.

use std::path::{Path, PathBuf};

use rlab_core::util::fs;

/// The message a resumed agent receives.
pub const RESUME_MESSAGE: &str =
    "Assay was closed while you were working. Continue the current step where you stopped.";

pub fn path(root: &Path) -> PathBuf {
    rlab_core::project::layout::working_path(root)
}

#[derive(Debug, Default)]
pub struct Interrupted {
    /// Agents that were working when Assay last closed, waiting for a decision.
    pub pending: Vec<String>,
    /// What the record on disk says now.
    saved: Vec<String>,
}

impl Interrupted {
    /// What was working when Assay last closed.
    pub fn load(root: &Path) -> rlab_core::Result<Interrupted> {
        let pending: Vec<String> = fs::read_json(&path(root))?.unwrap_or_default();
        Ok(Interrupted {
            saved: pending.clone(),
            pending,
        })
    }

    /// Record the agents working now, plus the earlier work still waiting for the
    /// researcher's decision, so closing Assay twice loses nothing and an agent stopped
    /// since is no longer offered.
    pub fn track(&mut self, root: &Path, working: Vec<String>) -> rlab_core::Result<()> {
        let mut record: Vec<String> = self.pending.iter().cloned().chain(working).collect();
        record.sort();
        record.dedup();
        if record == self.saved {
            return Ok(());
        }
        fs::write_json(&path(root), &record)?;
        self.saved = record;
        Ok(())
    }

    /// The researcher dealt with these (resumed or dismissed them).
    pub fn settle(&mut self, cards: &[String]) {
        self.pending.retain(|card| !cards.contains(card));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn working_agents_are_offered_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = Interrupted::load(dir.path()).unwrap();
        first
            .track(dir.path(), vec!["r0003".into(), "r0002".into()])
            .unwrap();
        let reopened = Interrupted::load(dir.path()).unwrap();
        assert_eq!(
            reopened.pending,
            vec!["r0002".to_string(), "r0003".to_string()]
        );
    }

    #[test]
    fn an_agent_stopped_after_a_restart_is_no_longer_recorded() {
        let dir = tempfile::tempdir().unwrap();
        Interrupted::load(dir.path())
            .unwrap()
            .track(dir.path(), vec!["r0002".into()])
            .unwrap();
        let mut reopened = Interrupted::load(dir.path()).unwrap();
        reopened
            .track(dir.path(), vec!["r0002".into(), "r0013".into()])
            .unwrap();
        // r0013 is stopped on purpose while r0002 still waits for a decision.
        reopened.settle(&["r0013".to_string()]);
        reopened.track(dir.path(), Vec::new()).unwrap();
        assert_eq!(
            Interrupted::load(dir.path()).unwrap().pending,
            vec!["r0002".to_string()]
        );
    }

    #[test]
    fn the_record_survives_until_the_researcher_decides() {
        let dir = tempfile::tempdir().unwrap();
        Interrupted::load(dir.path())
            .unwrap()
            .track(dir.path(), vec!["r0002".into()])
            .unwrap();
        let mut reopened = Interrupted::load(dir.path()).unwrap();
        reopened.track(dir.path(), Vec::new()).unwrap();
        assert_eq!(
            Interrupted::load(dir.path()).unwrap().pending,
            vec!["r0002".to_string()]
        );
        reopened.settle(&["r0002".to_string()]);
        reopened.track(dir.path(), Vec::new()).unwrap();
        assert!(Interrupted::load(dir.path()).unwrap().pending.is_empty());
    }
}
