//! Reopening a done substep with the researcher's notes: hlab-core moves it back to work
//! (so it is checked again), and its agent continues its own conversation with the notes.

use hlab_core::workflow::{self, Reopened};

use super::Workspace;
use crate::agents::AgentCommand;
use crate::agents::live::LiveSession;

impl Workspace {
    /// Reopen `task` with `notes` on what to change. Errors are shown, not returned.
    pub fn reopen_substep(&mut self, task: &str, notes: &str) {
        let reopened = match workflow::reopen(&self.root, task, notes) {
            Ok(reopened) => reopened,
            Err(err) => {
                self.error = Some(format!("Could not reopen it: {err}"));
                return;
            }
        };
        self.reload();
        let message = reopen_message(notes, &reopened);
        let running = self.agents.live.get(task).is_some_and(LiveSession::running);
        let command = if running {
            AgentCommand::Send(message)
        } else {
            AgentCommand::StartWith(message)
        };
        self.command(task, command);
        if !reopened.built_on.is_empty()
            && let Some(live) = self.agents.live.get_mut(task)
        {
            let warning = format!(
                "Already built on the old result, and not redone on their own: {}.",
                reopened.built_on.join(", ")
            );
            live.notice(&warning, true);
        }
    }
}

/// What the agent is told: the researcher's notes, that the work will be checked again,
/// and which later substeps used the old result.
fn reopen_message(notes: &str, reopened: &Reopened) -> String {
    let mut message = format!(
        "The researcher reopened this substep after it was done. What to change:\n\n{}\n\n\
         Make the change on step `{}`, then call complete_step again: the independent \
         checker will review the work again.",
        notes.trim(),
        reopened.step
    );
    if !reopened.built_on.is_empty() {
        message.push_str(&format!(
            "\n\nThese substeps already used the old result and are not redone on their own: \
             {}. When you finish, say what in them would need updating.",
            reopened.built_on.join(", ")
        ));
    }
    message
}
