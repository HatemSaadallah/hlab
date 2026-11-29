//! The Git tab's overview, read from git at most every few seconds. Every workspace change
//! asks for it again, which while an agent streams is several times a second, and each
//! read runs `git status` over the project, a remote lookup and `git log`. A git action
//! finishing (the researcher's or Assay's automatic commit) always gives a fresh read, so
//! what the researcher just did shows at once.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use rlab_app::git_slot::GIT;

use super::flight::Busy;
use super::view::{self, GitOverview};

/// The longest an overview is reused while nothing in the app changed the repository.
const AT_MOST_EVERY: Duration = Duration::from_secs(2);

struct Kept {
    root: PathBuf,
    /// The git slot's release count when it was read.
    releases: u64,
    at: Instant,
    overview: GitOverview,
}

pub struct Fresh {
    kept: Mutex<Option<Kept>>,
}

impl Fresh {
    pub const fn new() -> Fresh {
        Fresh {
            kept: Mutex::new(None),
        }
    }

    /// The overview of `root`, with `busy` as it is now.
    pub fn read(&self, root: &Path, busy: Option<Busy>) -> Result<GitOverview, String> {
        self.read_with(root, busy, GIT.releases(), view::read)
    }

    fn read_with(
        &self,
        root: &Path,
        busy: Option<Busy>,
        releases: u64,
        reader: impl FnOnce(&Path, Option<Busy>) -> Result<GitOverview, String>,
    ) -> Result<GitOverview, String> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(kept) = kept.as_ref().filter(|kept| {
            kept.root == root && kept.releases == releases && kept.at.elapsed() < AT_MOST_EVERY
        }) {
            let mut overview = kept.overview.clone();
            overview.busy = busy;
            return Ok(overview);
        }
        let overview = reader(root, busy)?;
        *kept = Some(Kept {
            root: root.to_path_buf(),
            releases,
            at: Instant::now(),
            overview: overview.clone(),
        });
        Ok(overview)
    }
}

pub static OVERVIEW: Fresh = Fresh::new();

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn counted<'a>(
        reads: &'a Cell<u32>,
    ) -> impl FnOnce(&Path, Option<Busy>) -> Result<GitOverview, String> + 'a {
        move |_, busy| {
            reads.set(reads.get() + 1);
            Ok(GitOverview {
                is_repo: false,
                busy,
                repo: None,
            })
        }
    }

    #[test]
    fn a_burst_of_refreshes_reads_git_once() {
        let fresh = Fresh::new();
        let reads = Cell::new(0);
        let root = Path::new("/projects/lpl");
        for _ in 0..5 {
            fresh.read_with(root, None, 0, counted(&reads)).unwrap();
        }
        assert_eq!(reads.get(), 1);
    }

    #[test]
    fn a_finished_git_action_or_another_project_reads_again() {
        let fresh = Fresh::new();
        let reads = Cell::new(0);
        let root = Path::new("/projects/lpl");
        fresh.read_with(root, None, 0, counted(&reads)).unwrap();
        fresh.read_with(root, None, 1, counted(&reads)).unwrap();
        assert_eq!(reads.get(), 2);
        let other = Path::new("/projects/other");
        fresh.read_with(other, None, 1, counted(&reads)).unwrap();
        assert_eq!(reads.get(), 3);
    }

    #[test]
    fn a_reused_overview_still_shows_what_is_running_now() {
        let fresh = Fresh::new();
        let reads = Cell::new(0);
        let root = Path::new("/projects/lpl");
        fresh.read_with(root, None, 0, counted(&reads)).unwrap();
        let busy = Busy {
            action: super::super::flight::GitAction::AutoCommit,
            label: "Committing finished substeps…".to_string(),
        };
        let reused = fresh
            .read_with(root, Some(busy.clone()), 0, counted(&reads))
            .unwrap();
        assert_eq!(reused.busy, Some(busy));
        assert_eq!(reads.get(), 1);
    }
}
