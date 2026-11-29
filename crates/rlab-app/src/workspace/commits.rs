//! Automatic commits, off the workspace thread: substeps that passed their check, Assay's
//! records right after a workflow revision is approved, and a catch-up pass for done and
//! dropped substeps that were never committed. Committing runs the
//! project's git hooks and pushing goes over the network, either of which can take
//! minutes, so the tick only hands the work to a thread of its own and collects what
//! happened on a later tick. That thread waits for the app's one git slot, so it never
//! races the researcher's own git actions for the index lock.

use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use super::Workspace;
use crate::Waker;
use crate::autocommit::{self, Failure, Request};
use crate::git_slot::{GIT, GitSlot, GitWork};

/// How often to look for done substeps that were never committed (one `git status`).
const CATCH_UP_EVERY: Duration = Duration::from_secs(60);

/// What one background pass did.
#[derive(Debug, Default)]
pub struct CommitReport {
    /// Whether it committed anything, so the project is read again.
    pub committed: bool,
    pub failures: Vec<Failure>,
}

#[derive(Default)]
pub struct Committer {
    /// Substeps whose check passed since the last pass started.
    passed: Vec<String>,
    /// A workflow revision approved since the last pass started.
    approved_revision: Option<u32>,
    running: Option<Receiver<CommitReport>>,
    caught_up_at: Option<Instant>,
}

impl Committer {
    /// Commit `card` on the next pass: its check passed.
    pub fn check_passed(&mut self, card: &str) {
        self.passed.push(card.to_string());
    }

    /// Commit Assay's records in the name of `revision` on the next pass, and catch up
    /// on the substeps it took out: the workflow was just changed.
    pub fn revision_approved(&mut self, revision: u32) {
        self.approved_revision = Some(revision);
    }

    /// The finished pass's report, if one finished since the last call.
    pub fn finished(&mut self) -> Option<CommitReport> {
        let report = self.running.as_ref()?.try_recv();
        match report {
            Ok(report) => {
                self.running = None;
                Some(report)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.running = None;
                Some(CommitReport {
                    committed: true,
                    failures: vec![Failure {
                        what: "finished substeps".to_string(),
                        error: "the commit stopped unexpectedly".to_string(),
                    }],
                })
            }
        }
    }

    /// Start a pass when there is something to do and none is running.
    pub fn start_if_due(&mut self, root: &Path, waker: &Waker, slot: &'static GitSlot) {
        if self.running.is_some() {
            return;
        }
        let due = self
            .caught_up_at
            .is_none_or(|at| at.elapsed() >= CATCH_UP_EVERY);
        let catch_up = due || self.approved_revision.is_some();
        if self.passed.is_empty() && !catch_up {
            return;
        }
        if catch_up {
            self.caught_up_at = Some(Instant::now());
        }
        let request = Request {
            passed: std::mem::take(&mut self.passed),
            catch_up,
            approved_revision: self.approved_revision.take(),
        };
        let (sender, receiver) = mpsc::channel();
        let (root, waker) = (root.to_path_buf(), waker.clone());
        std::thread::spawn(move || {
            let report = commit_pass(&root, &request, slot);
            // The workspace may have closed meanwhile; then nobody waits for the report.
            let _ = sender.send(report);
            waker();
        });
        self.running = Some(receiver);
    }
}

/// Work out what to commit without the slot (most passes find nothing), then commit
/// holding it.
fn commit_pass(root: &Path, request: &Request, slot: &'static GitSlot) -> CommitReport {
    let plan = match autocommit::plan(root, request) {
        Ok(plan) => plan,
        Err(err) => {
            return CommitReport {
                committed: false,
                failures: vec![Failure {
                    what: "finished substeps".to_string(),
                    error: err.to_string(),
                }],
            };
        }
    };
    if plan.is_empty() {
        return CommitReport::default();
    }
    let _held = slot.wait(GitWork::AutoCommit);
    CommitReport {
        committed: true,
        failures: autocommit::carry_out(root, &plan),
    }
}

impl Workspace {
    /// Collect a finished commit pass and start the next one when due. Returns whether
    /// the project changed.
    pub(super) fn run_commits(&mut self) -> bool {
        let report = self.commits.finished();
        self.commits.start_if_due(&self.root, &self.waker, &GIT);
        let Some(report) = report else {
            return false;
        };
        for failure in &report.failures {
            self.commit_failed(&failure.what, &failure.error);
        }
        if report.committed {
            self.reload();
        }
        report.committed || !report.failures.is_empty()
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

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::Arc;

    use super::*;

    fn git(root: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// A project in git with one done card whose notes were recorded as produced.
    fn done_project() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "test@example.org"]);
        git(root, &["config", "user.name", "Test"]);
        rlab_core::project::scaffold::init(root, None).unwrap();
        let kind = rlab_core::types::Kind::Feature;
        let card = rlab_core::project::scaffold::new_card(root, kind, "Write notes", None).unwrap();
        let id = card.meta.id.clone();
        let path = rlab_core::project::layout::cards_dir(root).join(format!("{id}.md"));
        let text = std::fs::read_to_string(&path).unwrap();
        let text = text.replace(
            &format!("status: {}", card.meta.status.name()),
            "status: done",
        );
        std::fs::write(&path, text).unwrap();
        std::fs::write(root.join("notes.md"), "notes").unwrap();
        let files = ["notes.md".to_string()];
        rlab_core::workflow::record_changed_files(root, &id, "work", &files).unwrap();
        (dir, id)
    }

    fn wait_for_report(committer: &mut Committer) -> CommitReport {
        let started = Instant::now();
        loop {
            if let Some(report) = committer.finished() {
                return report;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "no report");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_passed_substep_is_committed_off_the_calling_thread_once_git_is_free() {
        static SLOT: GitSlot = GitSlot::new();
        let (dir, id) = done_project();
        let root = dir.path();
        let researcher = SLOT.try_begin(GitWork::Commit).unwrap();
        let mut committer = Committer::default();
        committer.check_passed(&id);
        let waker: Waker = Arc::new(|| {});
        let asked = Instant::now();
        committer.start_if_due(root, &waker, &SLOT);
        assert!(asked.elapsed() < Duration::from_millis(500));
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            committer.finished().is_none(),
            "committed while git was busy"
        );
        assert!(git(root, &["log", "--oneline"]).is_empty());
        drop(researcher);
        let report = wait_for_report(&mut committer);
        assert!(report.committed && report.failures.is_empty(), "{report:?}");
        let files = git(root, &["log", "--name-only", "--format="]);
        assert!(files.lines().any(|file| file == "notes.md"), "{files}");
    }

    #[test]
    fn an_approved_revision_is_committed_at_once_under_its_name() {
        static SLOT: GitSlot = GitSlot::new();
        let (dir, _) = done_project();
        let root = dir.path();
        let mut committer = Committer::default();
        let waker: Waker = Arc::new(|| {});
        committer.start_if_due(root, &waker, &SLOT);
        wait_for_report(&mut committer);
        // The catch-up just ran, so only the approval makes this pass start.
        committer.revision_approved(2);
        committer.start_if_due(root, &waker, &SLOT);
        let report = wait_for_report(&mut committer);
        assert!(report.committed && report.failures.is_empty(), "{report:?}");
        let subjects = git(root, &["log", "--format=%s"]);
        assert!(
            subjects
                .lines()
                .any(|subject| subject == "Approve workflow revision 2"),
            "{subjects}"
        );
    }

    #[test]
    fn a_pass_with_nothing_to_commit_does_not_take_the_git_slot() {
        static SLOT: GitSlot = GitSlot::new();
        let dir = tempfile::tempdir().unwrap();
        let _researcher = SLOT.try_begin(GitWork::Push).unwrap();
        let mut committer = Committer::default();
        let waker: Waker = Arc::new(|| {});
        committer.start_if_due(dir.path(), &waker, &SLOT);
        let report = wait_for_report(&mut committer);
        assert!(
            !report.committed && report.failures.is_empty(),
            "{report:?}"
        );
    }
}
