//! What the researcher can do about a substep's independent check: run it, retry it,
//! or skip it (recorded as skipped, never as passed).

use crate::workspace::Workspace;

impl Workspace {
    /// `[check] enabled` in the project settings; an unreadable file keeps checks on.
    pub(crate) fn checks_enabled(&mut self) -> bool {
        match hlab_core::checker::config::ProjectChecks::load(&self.root) {
            Ok(checks) => checks.check.enabled,
            Err(err) => {
                self.error = Some(format!("Cannot read the checker settings: {err}"));
                true
            }
        }
    }

    /// Mark a substep waiting for its check as done without it, recorded as skipped.
    pub fn skip_check(&mut self, card_id: &str, reason: &str) {
        match hlab_core::checker::skip_check(&self.root, card_id, reason) {
            Ok(()) => {
                self.checks.last_error.remove(card_id);
                self.reload();
            }
            Err(err) => self.error = Some(format!("Could not skip the check: {err}")),
        }
    }
}
