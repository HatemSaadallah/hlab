//! One git action at a time. Two at once (a pull while staging, a push while committing,
//! Assay's automatic commit while the researcher commits) fight over git's index lock and
//! leave the researcher with a confusing error, so every action that changes the
//! repository holds the app's one git slot (rlab-app's `git_slot`), and the screen shows
//! what holds it.

use rlab_app::git_slot::{self, GitSlot, GitWork, Held};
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
    /// Assay committing substeps that passed their check.
    AutoCommit,
}

impl GitAction {
    fn work(self) -> GitWork {
        match self {
            GitAction::Init => GitWork::Init,
            GitAction::Stage => GitWork::Stage,
            GitAction::Unstage => GitWork::Unstage,
            GitAction::Discard => GitWork::Discard,
            GitAction::Commit => GitWork::Commit,
            GitAction::CommitAndSync => GitWork::CommitAndSync,
            GitAction::Sync => GitWork::Sync,
            GitAction::Pull => GitWork::Pull,
            GitAction::Push => GitWork::Push,
            GitAction::Fetch => GitWork::Fetch,
            GitAction::SetRemote => GitWork::SetRemote,
            GitAction::RemoveRemote => GitWork::RemoveRemote,
            GitAction::Publish => GitWork::Publish,
            GitAction::SaveAutomation => GitWork::SaveAutomation,
            GitAction::SignOut => GitWork::SignOut,
            GitAction::AutoCommit => GitWork::AutoCommit,
        }
    }

    fn of(work: GitWork) -> GitAction {
        match work {
            GitWork::Init => GitAction::Init,
            GitWork::Stage => GitAction::Stage,
            GitWork::Unstage => GitAction::Unstage,
            GitWork::Discard => GitAction::Discard,
            GitWork::Commit => GitAction::Commit,
            GitWork::CommitAndSync => GitAction::CommitAndSync,
            GitWork::Sync => GitAction::Sync,
            GitWork::Pull => GitAction::Pull,
            GitWork::Push => GitAction::Push,
            GitWork::Fetch => GitAction::Fetch,
            GitWork::SetRemote => GitAction::SetRemote,
            GitWork::RemoveRemote => GitAction::RemoveRemote,
            GitWork::Publish => GitAction::Publish,
            GitWork::SaveAutomation => GitAction::SaveAutomation,
            GitWork::SignOut => GitAction::SignOut,
            GitWork::AutoCommit => GitAction::AutoCommit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Busy {
    pub action: GitAction,
    pub label: String,
}

/// Take `slot` for `action`, or say in words what to wait for.
pub fn begin_on(slot: &'static GitSlot, action: GitAction) -> Result<Held, String> {
    slot.try_begin(action.work()).map_err(|current| {
        format!(
            "Wait a moment: Assay is still {}.",
            current.doing().to_lowercase()
        )
    })
}

/// What holds `slot`, for the busy line.
pub fn busy_on(slot: &GitSlot) -> Option<Busy> {
    slot.holder().map(|work| Busy {
        action: GitAction::of(work),
        label: format!("{}…", work.doing()),
    })
}

/// Take the app's git slot.
pub fn begin(action: GitAction) -> Result<Held, String> {
    begin_on(&git_slot::GIT, action)
}

/// What holds the app's git slot now.
pub fn busy() -> Option<Busy> {
    busy_on(&git_slot::GIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_action_waits_for_the_first_and_says_why() {
        static SLOT: GitSlot = GitSlot::new();
        let first = begin_on(&SLOT, GitAction::Sync).unwrap();
        assert_eq!(busy_on(&SLOT).unwrap().label, "Syncing with the remote…");
        let refused = begin_on(&SLOT, GitAction::Stage).err().unwrap();
        assert_eq!(
            refused,
            "Wait a moment: Assay is still syncing with the remote."
        );
        drop(first);
        assert_eq!(busy_on(&SLOT), None);
        assert!(begin_on(&SLOT, GitAction::Stage).is_ok());
    }

    #[test]
    fn an_automatic_commit_holds_the_tabs_buttons_too() {
        static SLOT: GitSlot = GitSlot::new();
        let _automatic = SLOT.wait(GitWork::AutoCommit);
        let busy = busy_on(&SLOT).unwrap();
        assert_eq!(busy.action, GitAction::AutoCommit);
        let refused = begin_on(&SLOT, GitAction::Commit).err().unwrap();
        assert_eq!(
            refused,
            "Wait a moment: Assay is still committing finished substeps."
        );
    }
}
