//! The top bar's live status (agents working, waiting for you, checks, the queue, the
//! usage limit and the GPU) with its list of everything going on, and the questions
//! agents wait on for the question pop-up.

use hlab_app::agents::LEAD_ID;
use hlab_app::workspace::Workspace;
use hlab_app::workspace::activity::Activity;
use serde::Serialize;

use super::chat_items::{QuestionView, question_view};
use super::status_card::unix_time_of;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ActivityKind {
    NeedsYou,
    LimitReached,
    Working,
    Checking,
    Queued,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRowView {
    /// A card id, or the lead's.
    pub agent: String,
    pub title: String,
    pub kind: ActivityKind,
    pub detail: String,
    /// When the current turn started (Unix seconds), while working.
    pub since: Option<f64>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ActivityGpuView {
    pub name: String,
    pub util_percent: f64,
    pub used_gib: f64,
    pub total_gib: f64,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ActivitySummary {
    pub working: u32,
    pub need_you: u32,
    pub checks: u32,
    pub queued: u32,
    pub limit_reached: bool,
    pub gpu: Option<ActivityGpuView>,
    /// Most urgent first.
    pub rows: Vec<ActivityRowView>,
    /// The lead waits for the researcher (a dot on the chat button).
    pub lead_needs_you: bool,
}

pub fn activity_summary(workspace: &Workspace) -> ActivitySummary {
    let agents = &workspace.agents;
    let (working, need_you) = agents.summary();
    let rows: Vec<ActivityRowView> = workspace
        .activity_rows()
        .into_iter()
        .map(|row| row_view(workspace, row.agent, row.activity))
        .collect();
    let gpu = workspace
        .monitor
        .as_ref()
        .and_then(|monitor| monitor.gpu.as_ref())
        .map(|gpu| ActivityGpuView {
            name: gpu.name.clone(),
            util_percent: f64::from(gpu.util_percent),
            used_gib: f64::from(gpu.mem_used_mib) / 1024.0,
            total_gib: f64::from(gpu.mem_total_mib) / 1024.0,
        });
    ActivitySummary {
        working: working as u32,
        need_you: need_you as u32,
        checks: workspace.checks.running_count() as u32,
        queued: agents.queue.len() as u32,
        limit_reached: agents.limit_reached(),
        gpu,
        lead_needs_you: agents.state(LEAD_ID).needs_attention(),
        rows,
    }
}

fn row_view(workspace: &Workspace, agent: String, activity: Activity) -> ActivityRowView {
    let (kind, detail, since) = match activity {
        Activity::NeedsYou => (
            ActivityKind::NeedsYou,
            "Waiting for your answer".to_string(),
            None,
        ),
        Activity::LimitReached => (
            ActivityKind::LimitReached,
            "Stopped by its usage limit".to_string(),
            None,
        ),
        Activity::Working { activity, since } => {
            (ActivityKind::Working, activity, Some(unix_time_of(since)))
        }
        Activity::Checking => (
            ActivityKind::Checking,
            "The independent checker is reviewing it".to_string(),
            None,
        ),
        Activity::Queued => (
            ActivityKind::Queued,
            "Waiting for a free session slot".to_string(),
            None,
        ),
    };
    ActivityRowView {
        title: workspace.agent_title(&agent),
        agent,
        kind,
        detail,
        since,
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WaitingQuestionView {
    pub card: String,
    /// Who asks: "The lead" or the card's title.
    pub from: String,
    pub request_id: String,
    pub question: QuestionView,
}

pub fn waiting_questions(workspace: &Workspace) -> Vec<WaitingQuestionView> {
    workspace
        .agents
        .waiting_questions()
        .into_iter()
        .map(|waiting| WaitingQuestionView {
            from: workspace.agent_title(&waiting.card),
            card: waiting.card,
            request_id: waiting.request_id,
            question: question_view(waiting.question),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use hlab_app::agents::AgentCommand;

    use super::super::fixture::{Fixture, ask};
    use super::*;

    #[test]
    fn nothing_running_gives_an_empty_summary() {
        let fx = Fixture::new(&[("e1", "implement")]);
        let summary = activity_summary(&fx.workspace);
        assert_eq!(
            (summary.working, summary.need_you, summary.queued),
            (0, 0, 0)
        );
        assert!(summary.rows.is_empty());
        assert!(!summary.lead_needs_you);
    }

    #[test]
    fn rows_name_the_card_and_say_what_it_does() {
        let mut fx = Fixture::new(&[("e1", "implement"), ("e2", "implement")]);
        fx.workspace.command("e1", AgentCommand::Start);
        fx.workspace.agents.live.get_mut("e1").unwrap().busy_since = Some(Instant::now());
        fx.workspace.agents.queue.push_back("e2".into());
        let summary = activity_summary(&fx.workspace);
        assert_eq!(summary.working, 1);
        assert_eq!(summary.queued, 1);
        let first = &summary.rows[0];
        assert_eq!(first.title, "Title of e1");
        assert_eq!(first.kind, ActivityKind::Working);
        assert!(first.since.is_some());
        assert_eq!(summary.rows[1].kind, ActivityKind::Queued);
    }

    #[test]
    fn a_question_from_the_lead_is_waiting_and_marks_the_chat() {
        let mut fx = Fixture::new(&[]);
        fx.workspace.command(LEAD_ID, AgentCommand::Start);
        let live = fx.workspace.agents.live.get_mut(LEAD_ID).unwrap();
        live.pending.push_back(ask("q1", "Which split?"));
        let questions = waiting_questions(&fx.workspace);
        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].from, "The lead");
        assert!(questions[0].question.options[0].recommended);
        assert!(activity_summary(&fx.workspace).lead_needs_you);
    }
}
