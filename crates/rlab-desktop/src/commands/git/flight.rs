//! One git action at a time. Two at once (a pull while staging, a push while committing)
//! fight over git's index lock and leave the researcher with a confusing error, so every
//! action that changes the repository takes the one slot and the screen shows what holds it.

use std::sync::Mutex;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum GitAction {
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
}

impl GitAction {
    /// What is happening, for the busy line ("Syncing with the remote…").
    fn doing(self) -> &'static str {
        match self {
            GitAction::Init => "Starting a repository",
            GitAction::Stage => "Staging",
            GitAction::Unstage => "Unstaging",
            GitAction::Discard => "Discarding changes",
            GitAction::Commit => "Committing",
            GitAction::CommitAndSync => "Committing and syncing",
            GitAction::Sync => "Syncing with the remote",
            GitAction::Pull => "Pulling from the remote",
            GitAction::Push => "Pushing to the remote",
            GitAction::Fetch => "Fetching from the remote",
            GitAction::SetRemote => "Saving the remote",
            GitAction::RemoveRemote => "Removing the remote",
            GitAction::Publish => "Publishing to GitHub",
            GitAction::SaveAutomation => "Saving the git settings",
            GitAction::SignOut => "Signing out of GitHub",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Busy {
    pub action: GitAction,
    pub label: String,
}

pub struct Slot {
    running: Mutex<Option<GitAction>>,
}

/// Holds the slot until dropped, so a failed or panicking action frees it too.
pub struct Flight {
    slot: &'static Slot,
}

impl Slot {
    pub const fn new() -> Slot {
        Slot {
            running: Mutex::new(None),
        }
    }

    pub fn begin(&'static self, action: GitAction) -> Result<Flight, String> {
        let mut running = self.lock();
        if let Some(current) = *running {
            return Err(format!(
                "Wait a moment: rlab is still {}.",
                current.doing().to_lowercase()
            ));
        }
        *running = Some(action);
        Ok(Flight { slot: self })
    }

    pub fn busy(&self) -> Option<Busy> {
        self.lock().map(|action| Busy {
            action,
            label: format!("{}…", action.doing()),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<GitAction>> {
        // A panic inside an action cannot leave the slot half-written: it is one value.
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        *self.slot.lock() = None;
    }
}

/// The slot every git command shares.
pub static GIT: Slot = Slot::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_action_waits_for_the_first_and_says_why() {
        static SLOT: Slot = Slot::new();
        let first = SLOT.begin(GitAction::Sync).unwrap();
        assert_eq!(SLOT.busy().unwrap().label, "Syncing with the remote…");
        let refused = SLOT.begin(GitAction::Stage).err().unwrap();
        assert_eq!(
            refused,
            "Wait a moment: rlab is still syncing with the remote."
        );
        drop(first);
        assert_eq!(SLOT.busy(), None);
        assert!(SLOT.begin(GitAction::Stage).is_ok());
    }

    #[test]
    fn an_action_that_panics_still_frees_the_slot() {
        static SLOT: Slot = Slot::new();
        let outcome = std::panic::catch_unwind(|| {
            let _flight = SLOT.begin(GitAction::Push).unwrap();
            panic!("push failed badly");
        });
        assert!(outcome.is_err());
        assert_eq!(SLOT.busy(), None);
    }
}
