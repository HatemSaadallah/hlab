//! One git action at a time in the whole app. Two at once (a pull while staging, an
//! automatic commit while the researcher commits) fight over git's index lock and leave a
//! confusing error, so every action that changes the repository holds the one slot: the
//! researcher's actions ask for it and are told to wait when it is taken, Assay's automatic
//! commits wait their turn.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// What holds the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitWork {
    Init,
    Stage,
    Unstage,
    Discard,
    Commit,
    CommitAndSync,
    Sync,
    Pull,
    Push,
    Fetch,
    SetRemote,
    RemoveRemote,
    Publish,
    SaveAutomation,
    SignOut,
    /// Assay committing (and maybe pushing) substeps that passed their check.
    AutoCommit,
}

impl GitWork {
    /// What is happening, for a busy line ("Syncing with the remote").
    pub fn doing(self) -> &'static str {
        match self {
            GitWork::Init => "Starting a repository",
            GitWork::Stage => "Staging",
            GitWork::Unstage => "Unstaging",
            GitWork::Discard => "Discarding changes",
            GitWork::Commit => "Committing",
            GitWork::CommitAndSync => "Committing and syncing",
            GitWork::Sync => "Syncing with the remote",
            GitWork::Pull => "Pulling from the remote",
            GitWork::Push => "Pushing to the remote",
            GitWork::Fetch => "Fetching from the remote",
            GitWork::SetRemote => "Saving the remote",
            GitWork::RemoveRemote => "Removing the remote",
            GitWork::Publish => "Publishing to GitHub",
            GitWork::SaveAutomation => "Saving the git settings",
            GitWork::SignOut => "Signing out of GitHub",
            GitWork::AutoCommit => "Committing finished substeps",
        }
    }
}

struct State {
    holder: Option<GitWork>,
    /// Counts every release, so a reader can tell the repository may have changed.
    releases: u64,
}

pub struct GitSlot {
    state: Mutex<State>,
    freed: Condvar,
}

/// Holds the slot until dropped, so a failed or panicking action frees it too.
pub struct Held {
    slot: &'static GitSlot,
}

impl GitSlot {
    pub const fn new() -> GitSlot {
        GitSlot {
            state: Mutex::new(State {
                holder: None,
                releases: 0,
            }),
            freed: Condvar::new(),
        }
    }

    /// Take the slot now, or say what holds it.
    pub fn try_begin(&'static self, work: GitWork) -> Result<Held, GitWork> {
        let mut state = self.lock();
        if let Some(current) = state.holder {
            return Err(current);
        }
        state.holder = Some(work);
        Ok(Held { slot: self })
    }

    /// Take the slot, waiting for whatever holds it to finish. Blocks: never call it on
    /// the workspace thread.
    pub fn wait(&'static self, work: GitWork) -> Held {
        let mut state = self.lock();
        while state.holder.is_some() {
            state = self
                .freed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.holder = Some(work);
        Held { slot: self }
    }

    pub fn holder(&self) -> Option<GitWork> {
        self.lock().holder
    }

    /// How many times the slot has been let go: when it changes, something may have
    /// changed the repository.
    pub fn releases(&self) -> u64 {
        self.lock().releases
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic inside an action cannot leave the state half-written: it is two values
        // set together.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for GitSlot {
    fn default() -> Self {
        GitSlot::new()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut state = self.slot.lock();
        state.holder = None;
        state.releases += 1;
        drop(state);
        self.slot.freed.notify_one();
    }
}

/// The slot every git action in the app shares.
pub static GIT: GitSlot = GitSlot::new();

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_second_action_is_told_what_holds_the_slot() {
        static SLOT: GitSlot = GitSlot::new();
        let first = SLOT.try_begin(GitWork::Sync).unwrap();
        assert_eq!(SLOT.try_begin(GitWork::Stage).err(), Some(GitWork::Sync));
        drop(first);
        assert_eq!(SLOT.holder(), None);
        assert_eq!(SLOT.releases(), 1);
        assert!(SLOT.try_begin(GitWork::Stage).is_ok());
    }

    #[test]
    fn a_waiting_action_runs_once_the_slot_is_free() {
        static SLOT: GitSlot = GitSlot::new();
        let first = SLOT.try_begin(GitWork::Commit).unwrap();
        let waiter = std::thread::spawn(|| {
            let _held = SLOT.wait(GitWork::AutoCommit);
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(!waiter.is_finished());
        drop(first);
        waiter.join().unwrap();
        assert_eq!(SLOT.holder(), None);
    }

    #[test]
    fn an_action_that_panics_still_frees_the_slot() {
        static SLOT: GitSlot = GitSlot::new();
        let outcome = std::panic::catch_unwind(|| {
            let _held = SLOT.try_begin(GitWork::Push).unwrap();
            panic!("push failed badly");
        });
        assert!(outcome.is_err());
        assert_eq!(SLOT.holder(), None);
    }
}
