//! Automatic commits on the tick: catching up on done substeps that were never
//! committed, and recording any failure where the researcher will find it.

use std::time::{Duration, Instant};

use super::Workspace;

/// How often to look for done substeps that were never committed (one `git status`).
const CATCH_UP_EVERY: Duration = Duration::from_secs(60);

impl Workspace {
    pub(super) fn catch_up_commits(&mut self) {
        if self
            .commits_checked_at
            .is_some_and(|at| at.elapsed() < CATCH_UP_EVERY)
        {
            return;
        }
        self.commits_checked_at = Some(Instant::now());
        match crate::autocommit::catch_up(&self.root) {
            Ok(committed) if !committed.is_empty() => self.reload(),
            Ok(_) => {}
            Err(err) => self.commit_failed("done substeps", &err.to_string()),
        }
    }

    /// Show a failed automatic commit and keep it in the decision log: a message on screen
    /// alone is easy to miss, and the work stays uncommitted until someone acts.
    pub(super) fn commit_failed(&mut self, what: &str, err: &str) {
        let message = format!("Automatic commit of {what} failed: {err}");
        if let Err(log_err) = rlab_core::project::decisions::event(&self.root, None, &message) {
            self.error = Some(format!(
                "{message} (and the decision log failed: {log_err})"
            ));
            return;
        }
        self.error = Some(message);
    }
}
