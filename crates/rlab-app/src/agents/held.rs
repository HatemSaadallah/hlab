//! Substeps stopped on purpose, by the researcher or the lead. rlab starts ready workflow
//! substeps by itself; without this record a stopped substep was started again the next
//! time rlab opened, because nothing said it had been stopped. The record is
//! `.rlab/state/held.json` (not committed). Only an explicit start (Start, a message, the
//! lead starting or messaging it, resuming it) releases a substep.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rlab_core::util::fs;

pub fn path(root: &Path) -> PathBuf {
    rlab_core::project::layout::state_dir(root).join("held.json")
}

#[derive(Debug, Default)]
pub struct Held {
    cards: BTreeSet<String>,
}

impl Held {
    pub fn load(root: &Path) -> rlab_core::Result<Held> {
        let cards: BTreeSet<String> = fs::read_json(&path(root))?.unwrap_or_default();
        Ok(Held { cards })
    }

    pub fn contains(&self, card_id: &str) -> bool {
        self.cards.contains(card_id)
    }

    pub fn hold(&mut self, root: &Path, card_id: &str) -> rlab_core::Result<()> {
        if self.cards.insert(card_id.to_string()) {
            fs::write_json(&path(root), &self.cards)?;
        }
        Ok(())
    }

    pub fn release(&mut self, root: &Path, card_id: &str) -> rlab_core::Result<()> {
        if self.cards.remove(card_id) {
            fs::write_json(&path(root), &self.cards)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_survives_a_restart_until_released() {
        let dir = tempfile::tempdir().unwrap();
        let mut held = Held::load(dir.path()).unwrap();
        held.hold(dir.path(), "r0013").unwrap();
        let mut reopened = Held::load(dir.path()).unwrap();
        assert!(reopened.contains("r0013"));
        reopened.release(dir.path(), "r0013").unwrap();
        assert!(!Held::load(dir.path()).unwrap().contains("r0013"));
    }
}
