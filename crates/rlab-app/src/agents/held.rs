//! Substeps stopped on purpose, by the researcher or the lead. Assay starts ready workflow
//! substeps by itself; without this record a stopped substep was started again the next
//! time Assay opened, because nothing said it had been stopped. The record is
//! `.rlab/state/held.json` (not committed). Only an explicit start (Start, a message, the
//! lead starting or messaging it, resuming it) releases a substep.
//!
//! A change to the workflow being drafted also holds substeps, and remembers which in
//! `.rlab/state/revision-held.json`: approving or discarding the change releases those,
//! unless the researcher started or stopped one themselves in the meantime, which makes
//! its hold (or its release) theirs.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rlab_core::util::fs;

pub fn path(root: &Path) -> PathBuf {
    rlab_core::project::layout::state_dir(root).join("held.json")
}

fn revision_path(root: &Path) -> PathBuf {
    rlab_core::project::layout::state_dir(root).join("revision-held.json")
}

#[derive(Debug, Default)]
pub struct Held {
    cards: BTreeSet<String>,
    /// The holds a change being drafted placed, a subset of `cards`.
    by_revision: BTreeSet<String>,
}

impl Held {
    pub fn load(root: &Path) -> rlab_core::Result<Held> {
        let cards: BTreeSet<String> = fs::read_json(&path(root))?.unwrap_or_default();
        let by_revision: BTreeSet<String> =
            fs::read_json(&revision_path(root))?.unwrap_or_default();
        Ok(Held { cards, by_revision })
    }

    pub fn contains(&self, card_id: &str) -> bool {
        self.cards.contains(card_id)
    }

    /// An explicit stop: the hold is the researcher's, whatever placed it first.
    pub fn hold(&mut self, root: &Path, card_id: &str) -> rlab_core::Result<()> {
        let added = self.cards.insert(card_id.to_string());
        let claimed = self.by_revision.remove(card_id);
        self.save(root, added, claimed)
    }

    pub fn release(&mut self, root: &Path, card_id: &str) -> rlab_core::Result<()> {
        let removed = self.cards.remove(card_id);
        let claimed = self.by_revision.remove(card_id);
        self.save(root, removed, claimed)
    }

    /// Hold `card_id` for a change being drafted, unless it is already held.
    pub fn hold_for_revision(&mut self, root: &Path, card_id: &str) -> rlab_core::Result<()> {
        if self.cards.contains(card_id) {
            return Ok(());
        }
        self.cards.insert(card_id.to_string());
        self.by_revision.insert(card_id.to_string());
        self.save(root, true, true)
    }

    /// Release every hold the change placed that is still its own. Returns those.
    pub fn release_revision_holds(&mut self, root: &Path) -> rlab_core::Result<Vec<String>> {
        let released: Vec<String> = std::mem::take(&mut self.by_revision).into_iter().collect();
        for card_id in &released {
            self.cards.remove(card_id);
        }
        self.save(root, true, true)?;
        Ok(released)
    }

    fn save(&self, root: &Path, cards: bool, by_revision: bool) -> rlab_core::Result<()> {
        if cards {
            fs::write_json(&path(root), &self.cards)?;
        }
        if by_revision {
            fs::write_json(&revision_path(root), &self.by_revision)?;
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

    #[test]
    fn a_change_releases_only_the_holds_still_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut held = Held::load(root).unwrap();
        held.hold(root, "stopped-before").unwrap();
        for card in [
            "stopped-before",
            "untouched",
            "started-then-stopped",
            "started",
        ] {
            held.hold_for_revision(root, card).unwrap();
        }
        held.release(root, "started-then-stopped").unwrap();
        held.hold(root, "started-then-stopped").unwrap();
        held.release(root, "started").unwrap();
        let mut reopened = Held::load(root).unwrap();
        assert_eq!(
            reopened.release_revision_holds(root).unwrap(),
            ["untouched"]
        );
        let after = Held::load(root).unwrap();
        assert!(after.contains("stopped-before"));
        assert!(after.contains("started-then-stopped"));
        assert!(!after.contains("untouched"));
        assert!(!after.contains("started"));
    }
}
