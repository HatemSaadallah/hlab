//! The project lead: the agent behind the project chat. It reads the whole workflow and
//! acts on other agents; those actions reach the studio as permission prompts for its
//! `message_substep`, `start_substep` and `stop_substep` tools, which this module carries
//! out and answers.

use hlab_core::agent::{LEAD_ID, PermissionRequest};
use hlab_core::project::decisions::{self, Author, Entry};
use hlab_core::project::plan;
use serde_json::Value;

use super::live::{LiveSession, SessionChoice};
use super::{AgentCommand, AgentContext, Agents};

/// Something the lead asked the studio to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeadAction {
    Message { substep: String, message: String },
    Start { substep: String },
    Stop { substep: String },
}

impl LeadAction {
    fn from_request(request: &PermissionRequest) -> Option<LeadAction> {
        let field = |name: &str| {
            request.input[name]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let substep = field("substep");
        match request.tool_name.as_str() {
            "mcp__hlab__message_substep" => Some(LeadAction::Message {
                substep,
                message: field("message"),
            }),
            "mcp__hlab__start_substep" => Some(LeadAction::Start { substep }),
            "mcp__hlab__stop_substep" => Some(LeadAction::Stop { substep }),
            _ => None,
        }
    }

    fn substep(&self) -> &str {
        match self {
            LeadAction::Message { substep, .. }
            | LeadAction::Start { substep }
            | LeadAction::Stop { substep } => substep,
        }
    }
}

impl LiveSession {
    /// The lead's waiting studio action, taken off its queue.
    fn take_lead_action(&mut self) -> Option<(PermissionRequest, LeadAction)> {
        let action = LeadAction::from_request(self.pending.front()?)?;
        let request = self.pending.pop_front()?;
        Some((request, action))
    }

    /// Tell the lead how its action went, through the tool call's `result` field.
    fn answer_lead_action(&mut self, request: &PermissionRequest, outcome: &str) {
        let Some(session) = self.session_mut() else {
            return;
        };
        let mut input = request.input.clone();
        if let Some(fields) = input.as_object_mut() {
            fields.insert("result".to_string(), Value::String(outcome.to_string()));
        }
        if let Err(err) = session.allow(&request.request_id, &input) {
            self.notice(&format!("Could not answer the lead: {err}"), true);
        }
    }
}

impl Agents {
    /// Start the lead (resuming its conversation when it has one).
    pub(super) fn start_lead(
        &mut self,
        ctx: &AgentContext,
        choice: SessionChoice,
    ) -> Option<String> {
        let mut live = match LiveSession::start_lead(ctx.root, choice, ctx.wake()) {
            Ok(live) => live,
            Err(err) => return Some(err),
        };
        if let Some(project) = ctx.project {
            match project.trace(LEAD_ID) {
                Ok(trace) => live.replay(&trace),
                Err(err) => live.notice(&format!("Could not read the trace: {err}"), true),
            }
        }
        self.hand_over_if_moved(ctx, LEAD_ID, &mut live);
        let prompt = self.first_prompts.remove(LEAD_ID);
        super::starting::deliver_prompt(&mut live, prompt);
        self.live.insert(LEAD_ID.to_string(), live);
        None
    }

    /// Carry out what the lead asked the studio to do. Returns whether anything ran.
    pub(super) fn run_lead_actions(&mut self, ctx: &AgentContext) -> bool {
        let mut ran = false;
        while let Some((request, action)) = self
            .live
            .get_mut(LEAD_ID)
            .and_then(LiveSession::take_lead_action)
        {
            let outcome = self.perform(ctx, &action);
            if let Some(lead) = self.live.get_mut(LEAD_ID) {
                lead.answer_lead_action(&request, &outcome);
            }
            ran = true;
        }
        ran
    }

    fn perform(&mut self, ctx: &AgentContext, action: &LeadAction) -> String {
        let Some(task) = task_of(ctx, action.substep()) else {
            return format!(
                "There is no substep called `{}` in the approved workflow.",
                action.substep()
            );
        };
        let title = ctx
            .project
            .and_then(|project| project.card(&task))
            .map_or(task.clone(), |card| card.meta.title.clone());
        let (outcome, logged) = match action {
            LeadAction::Message { message, .. } => {
                let running = self.live.get(&task).is_some_and(LiveSession::running);
                if running {
                    // The lead is putting a blocked substep back to work.
                    if let Err(err) = hlab_core::workflow::unblock(ctx.root, &task, Author::Lead) {
                        return format!("Could not mark “{title}” as worked on again: {err}");
                    }
                    let shown = format!("From the lead: {message}");
                    if let Some(live) = self.live.get_mut(&task) {
                        live.send_automatic(
                            &format!("Message from the project lead: {message}"),
                            &shown,
                        );
                    }
                } else if let Some(error) = self
                    .release_hold(ctx.root, &task, Author::Lead)
                    .or_else(|| {
                        self.apply(
                            ctx,
                            &task,
                            AgentCommand::StartAutomatic {
                                message: format!("Message from the project lead: {message}"),
                                shown: format!("From the lead: {message}"),
                            },
                        )
                    })
                {
                    return format!("Could not start “{title}”: {error}");
                }
                (
                    format!("Delivered to “{title}”."),
                    format!("Told “{title}”: {message}"),
                )
            }
            LeadAction::Start { .. } => match self
                .release_hold(ctx.root, &task, Author::Lead)
                .or_else(|| self.request_start(ctx, &task))
            {
                Some(error) => return format!("Could not start “{title}”: {error}"),
                None if self.is_queued(&task) => (
                    format!("“{title}” is queued for a free session slot."),
                    format!("Started “{title}” (queued)"),
                ),
                None => (format!("Started “{title}”."), format!("Started “{title}”")),
            },
            LeadAction::Stop { .. } => match self.apply(ctx, &task, AgentCommand::Stop) {
                Some(error) => (
                    format!("Stopped “{title}”, but: {error}"),
                    format!("Stopped “{title}” ({error})"),
                ),
                None => (format!("Stopped “{title}”."), format!("Stopped “{title}”")),
            },
        };
        let entry = Entry {
            author: Author::Lead,
            task: Some(&task),
            what: &logged,
            why: None,
        };
        match decisions::record(ctx.root, &entry) {
            Ok(()) => outcome,
            Err(err) => format!("{outcome} (The decision log could not be written: {err})"),
        }
    }
}

/// The task carrying out `substep` (a substep id, or already a task id).
fn task_of(ctx: &AgentContext, substep: &str) -> Option<String> {
    let manifest = plan::load_manifest(ctx.root).ok()??;
    manifest.task_of(substep).map(str::to_string).or_else(|| {
        manifest
            .tasks
            .values()
            .find(|task| *task == substep)
            .cloned()
    })
}
