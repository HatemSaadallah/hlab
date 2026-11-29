//! What the researcher's words to an agent do: a message to a running agent, the first
//! instruction for a stopped one, an answer to its question, or a note under a substep
//! that is done or being checked (which must not change its files).

use std::path::PathBuf;

use rlab_core::types::Status;

use super::Workspace;
use crate::agents::AgentCommand;
use crate::agents::live::{LiveSession, prompt_with_attachments};
use crate::agents::questions::question_of;

/// Added to a message for an agent whose substep passed its check: its work stays as
/// checked unless the researcher reopens it.
pub const SETTLED_NOTE: &str = "(This substep is done and passed its independent check. \
Answer the researcher without changing its files; if something should change, say so and \
the researcher will reopen it.)";

/// Added to a message for an agent whose substep is being checked.
pub const CHECKING_NOTE: &str = "(This substep is with the independent checker. Answer the \
researcher without changing its files until the check is done.)";

/// The command the chat composer sends: an answer while a question waits, a message to a
/// running agent, the first instruction for a stopped one, or a plain start when it is
/// stopped and the box is empty. A running agent with an empty box gets nothing.
pub fn composer_command(answering: bool, running: bool, prompt: String) -> Option<AgentCommand> {
    match (answering, running, prompt.is_empty()) {
        (true, _, true) | (false, true, true) => None,
        (true, _, false) => Some(AgentCommand::Resolve {
            allow: true,
            answer: Some(prompt),
        }),
        (false, true, false) => Some(AgentCommand::Send(prompt)),
        (false, false, false) => Some(AgentCommand::StartWith(prompt)),
        (false, false, true) => Some(AgentCommand::Start),
    }
}

/// The note a message to a substep's agent carries, from the substep's status.
pub fn substep_note(status: Status) -> Option<&'static str> {
    match status {
        Status::Done => Some(SETTLED_NOTE),
        Status::Check => Some(CHECKING_NOTE),
        _ => None,
    }
}

/// The researcher's message as the chat shows it: without the note Assay added for the agent.
pub fn shown_text(text: &str) -> &str {
    [SETTLED_NOTE, CHECKING_NOTE]
        .into_iter()
        .find_map(|note| text.strip_suffix(note))
        .map_or(text, str::trim_end)
}

/// Why a check was skipped, for the card's record.
pub fn skip_reason(checker_error: Option<&str>) -> String {
    checker_error.map_or_else(
        || "skipped by the researcher".to_string(),
        |error| format!("the checker could not run ({error})"),
    )
}

impl Workspace {
    pub fn agent_running(&self, card_id: &str) -> bool {
        self.agents
            .live
            .get(card_id)
            .is_some_and(LiveSession::running)
    }

    /// Give `card_id`'s agent `text`: sent if it runs, else it starts with it.
    pub fn message(&mut self, card_id: &str, text: String) {
        let command = if self.agent_running(card_id) {
            AgentCommand::Send(text)
        } else {
            AgentCommand::StartWith(text)
        };
        self.command(card_id, command);
    }

    /// The note box under a substep. A done or checked substep's agent is told to leave
    /// its files alone. Returns whether anything was sent.
    pub fn note_to_substep(&mut self, task: &str, text: &str, attachments: &[PathBuf]) -> bool {
        let prompt = prompt_with_attachments(text, attachments);
        if prompt.is_empty() {
            return false;
        }
        let status = self
            .project
            .as_ref()
            .and_then(|project| project.card(task))
            .map(|card| card.meta.status);
        let message = match status.and_then(substep_note) {
            Some(note) => format!("{prompt}\n\n{note}"),
            None => prompt,
        };
        self.message(task, message);
        true
    }

    /// The chat composer: answers a waiting question, leaves any other waiting request to
    /// its Allow/Deny form, and otherwise follows [`composer_command`]. Returns whether
    /// anything was sent, so the composer knows to clear.
    pub fn submit_chat(&mut self, card_id: &str, text: &str, attachments: &[PathBuf]) -> bool {
        let front = self
            .agents
            .live
            .get(card_id)
            .and_then(|live| live.pending.front());
        let answering = match front {
            Some(request) if question_of(request).is_some() => true,
            Some(_) => return false,
            None => false,
        };
        let prompt = prompt_with_attachments(text, attachments);
        let running = self.agent_running(card_id);
        let Some(command) = composer_command(answering, running, prompt) else {
            return false;
        };
        self.command(card_id, command);
        true
    }

    /// Answer the question `request_id`, if it is still the one the agent waits on.
    pub fn answer_question(
        &mut self,
        card_id: &str,
        request_id: &str,
        answer: String,
    ) -> Result<(), String> {
        self.check_front_request(card_id, request_id)?;
        let command = AgentCommand::Resolve {
            allow: true,
            answer: Some(answer),
        };
        self.command(card_id, command);
        Ok(())
    }

    /// Allow or deny `request_id` (a deny skips a question), if it still waits.
    pub fn resolve_request(
        &mut self,
        card_id: &str,
        request_id: &str,
        allow: bool,
    ) -> Result<(), String> {
        self.check_front_request(card_id, request_id)?;
        let command = AgentCommand::Resolve {
            allow,
            answer: None,
        };
        self.command(card_id, command);
        Ok(())
    }

    /// Another window or the agent itself may have settled it already; answering the
    /// next request in the queue by mistake would be worse than saying so.
    fn check_front_request(&self, card_id: &str, request_id: &str) -> Result<(), String> {
        let front = self
            .agents
            .live
            .get(card_id)
            .and_then(|live| live.pending.front());
        match front {
            Some(request) if request.request_id == request_id => Ok(()),
            _ => Err("That request was already answered.".to_string()),
        }
    }

    /// Mark a substep done without its check, recording why: the checker's failure if
    /// it could not run, else the researcher's choice.
    pub fn skip_check_by_researcher(&mut self, task: &str) {
        let reason = skip_reason(self.checks.last_error.get(task).map(String::as_str));
        self.skip_check(task, &reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_composer_matrix_covers_every_case() {
        let text = || "hello".to_string();
        assert!(composer_command(true, true, String::new()).is_none());
        assert!(composer_command(false, true, String::new()).is_none());
        assert!(matches!(
            composer_command(true, false, text()),
            Some(AgentCommand::Resolve {
                allow: true,
                answer: Some(_)
            })
        ));
        assert!(matches!(
            composer_command(false, true, text()),
            Some(AgentCommand::Send(_))
        ));
        assert!(matches!(
            composer_command(false, false, text()),
            Some(AgentCommand::StartWith(_))
        ));
        assert!(matches!(
            composer_command(false, false, String::new()),
            Some(AgentCommand::Start)
        ));
    }

    #[test]
    fn done_and_checked_substeps_carry_their_note() {
        assert_eq!(substep_note(Status::Done), Some(SETTLED_NOTE));
        assert_eq!(substep_note(Status::Check), Some(CHECKING_NOTE));
        assert_eq!(substep_note(Status::Implement), None);
    }

    #[test]
    fn the_chat_shows_the_message_without_the_note() {
        let sent = format!("Why 3 seeds?\n\n{SETTLED_NOTE}");
        assert_eq!(shown_text(&sent), "Why 3 seeds?");
        assert_eq!(shown_text("plain"), "plain");
    }

    #[test]
    fn a_skipped_check_says_why() {
        assert_eq!(skip_reason(None), "skipped by the researcher");
        assert_eq!(
            skip_reason(Some("usage limit")),
            "the checker could not run (usage limit)"
        );
    }
}
