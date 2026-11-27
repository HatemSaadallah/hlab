//! Turning an approved substep into a task: its playbook (do the work, then the
//! independent check) and its card, which tells the agent where it sits in the workflow.

use std::collections::BTreeMap;

use super::proposal::{MajorStep, Proposal, Substep};
use crate::project::card::{Card, CardMeta};
use crate::project::playbook::{Playbook, Step};
use crate::types::{Kind, Status, StepKind};

pub const WORK_STEP: &str = "work";

/// What a task needs to know about its workflow.
pub struct TaskContext<'a> {
    pub workflow_id: &'a str,
    pub prompt: &'a str,
    pub proposal: &'a Proposal,
    /// Substep id → task id, for every substep.
    pub tasks: &'a BTreeMap<String, String>,
}

/// Sweeps fan out into children, which a single generated task cannot do, so a sweep's
/// substeps run as ordinary tasks.
pub fn task_kind(kind: Kind) -> Kind {
    if kind == Kind::Sweep {
        Kind::Feature
    } else {
        kind
    }
}

pub fn task_playbook(task_id: &str, major: &MajorStep, substep: &Substep) -> Playbook {
    let summary = [major.summary.trim(), substep.summary.trim()]
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    let work = Step {
        id: WORK_STEP.to_string(),
        title: substep.title.clone(),
        kind: substep.kind,
        summary,
        produces: substep.produces.clone(),
        tools: substep.tools.clone(),
        ask: substep.ask.clone(),
        gate: substep.gate.map(|gate| gate.id().to_string()),
        subagent: substep.subagent.clone(),
    };
    let check = Step {
        id: "check".to_string(),
        title: "Independent check".to_string(),
        kind: StepKind::Check,
        summary: "Verify the substep is complete and its outputs meet the request.".to_string(),
        produces: Vec::new(),
        tools: Vec::new(),
        ask: Vec::new(),
        gate: None,
        subagent: None,
    };
    Playbook {
        id: format!("generated-{task_id}"),
        title: format!("{} · {}", major.title, substep.title),
        summary: substep.summary.clone(),
        steps: vec![work, check],
    }
}

pub fn task_card(
    context: &TaskContext,
    task_id: &str,
    playbook: &Playbook,
    major: &MajorStep,
    substep: &Substep,
) -> Card {
    let body = format!(
        "{prompt}\n\n## Workflow\n{workflow}\n\n## Major step\n{major_title}: {major_summary}\n\n## Substep\n{title}: {summary}\n\n## Prerequisites\n{prerequisites}\n",
        prompt = context.prompt.trim(),
        workflow = context.proposal.title,
        major_title = major.title,
        major_summary = major.summary,
        title = substep.title,
        summary = substep.summary,
        prerequisites = prerequisites(context, substep),
    );
    Card {
        meta: CardMeta {
            id: task_id.to_string(),
            kind: task_kind(context.proposal.kind),
            title: substep.title.clone(),
            playbook: playbook.id.clone(),
            step: WORK_STEP.to_string(),
            status: Status::Plan,
            gates: Default::default(),
            baseline: None,
            parent: Some(context.workflow_id.to_string()),
            links: Vec::new(),
            bound_hash: None,
            questions: Vec::new(),
            budget_hours: None,
        },
        body,
    }
}

/// Each prerequisite with its task and the files it produced, so the agent can use them.
fn prerequisites(context: &TaskContext, substep: &Substep) -> String {
    if substep.depends_on.is_empty() {
        return "None: this substep can run alongside other ready substeps.".to_string();
    }
    let lines: Vec<String> = substep
        .depends_on
        .iter()
        .map(|dependency| {
            let task = context.tasks.get(dependency).map_or("?", String::as_str);
            let title = context
                .proposal
                .substep(dependency)
                .map_or(dependency.as_str(), |step| step.title.as_str());
            let outputs: Vec<String> = context
                .proposal
                .substep(dependency)
                .map(|step| {
                    step.produces
                        .iter()
                        .map(|path| path.replace("{id}", task))
                        .collect()
                })
                .unwrap_or_default();
            let outputs = if outputs.is_empty() {
                String::new()
            } else {
                format!(" Outputs: {}.", outputs.join(", "))
            };
            format!("- {title} (task `{task}`), checked and done before this one starts.{outputs}")
        })
        .collect();
    lines.join("\n")
}
