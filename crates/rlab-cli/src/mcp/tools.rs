//! The workflow tools every agent gets: completing a step, reporting a blocker, recording
//! a decision, proposing a plan, and the answer side of `ask_user`.

use rlab_core::project::Project;
use rlab_core::project::decisions;
use rlab_core::project::plan::{self, Proposal};
use rlab_core::project::playbook::Playbook;
use rlab_core::types::{Gate, Kind, StepKind};
use rlab_core::workflow::{self, Advanced};
use serde_json::{Value, json};

use super::{Context, tool_text};

pub const COMPLETE_TOOL: &str = "complete_step";
pub const BLOCKED_TOOL: &str = "report_blocked";
pub const PROPOSE_TOOL: &str = "propose_flow";
pub const DECISION_TOOL: &str = "record_decision";

const DECISION_DESCRIPTION: &str = "Add a decision you made to the project's decision log \
(research/decision-log.md), with the reason. Use it for every choice the plan did not dictate: \
a dataset split, a hyperparameter, a deviation from the paper, a library, a shortcut you took. \
The researcher and the checker read the log to understand why the work looks the way it does.";

const BLOCKED_DESCRIPTION: &str = "Report that the card cannot continue as planned: data or \
resources are missing, the budget cannot cover it, or the premise turned out wrong. The card \
waits for the researcher. Use this instead of improvising: never substitute synthetic or \
different data, a different metric, or a smaller experiment without asking. Waiting for your \
runs or for cluster capacity is not a block: end your turn instead, and Assay tells you when \
each run ends.";

const COMPLETE_DESCRIPTION: &str = "Finish the card's current playbook step. Assay checks the \
step's required files and, for gate steps, the gate, then moves the card on and tells you \
what the next step needs. If it refuses, fix what it reports and call it again. You cannot \
complete the checker step: an independent checker reviews the card.";

pub fn ask_tool_definition() -> Value {
    rlab_core::agent::tools::ask_tool_definition()
}

pub fn complete_tool_definition() -> Value {
    json!({
        "name": COMPLETE_TOOL,
        "description": COMPLETE_DESCRIPTION,
        "inputSchema": {
            "type": "object",
            "properties": {
                "step": { "type": "string", "description": "Id of the step you finished." },
                "note": { "type": "string", "description": "One line on what you did." },
                "files": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Project-relative paths of files you created or changed in this step by running commands rather than with your file tools: lock files from `uv add`, figures or data a script wrote, downloaded papers. A folder stands for everything in it. They are committed with this substep and shown to the checker."
                }
            },
            "required": ["step"]
        }
    })
}

pub fn propose_tool_definition() -> Value {
    json!({
        "name": PROPOSE_TOOL,
        "description": "Submit or revise the workflow while planning a new one. Major steps group substeps; depends_on (required, [] for none) says which substeps must pass their checks first, so independent substeps run in parallel. Assay validates and saves it as a draft; it cannot start work. The researcher approves it in the studio. An approved workflow is never replaced this way: the lead changes it with propose_revision, and a revision planner submits with submit_revision.",
        "inputSchema": workflow_schema()
    })
}

/// The JSON schema of a whole workflow: major steps (`phases`) holding substeps.
pub fn workflow_schema() -> Value {
    let kinds: Vec<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
    let step_kinds: Vec<&str> = StepKind::PLANNABLE.iter().map(|kind| kind.name()).collect();
    let gates: Vec<&str> = Gate::PLANNABLE.iter().map(|gate| gate.id()).collect();
    let id = json!({ "type": "string", "pattern": "^[a-z0-9_-]+$" });
    let strings = json!({ "type": "array", "items": { "type": "string" } });
    let substep = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "id": id,
            "title": { "type": "string" },
            "kind": { "type": "string", "enum": step_kinds },
            "summary": { "type": "string" },
            "depends_on": strings,
            "produces": strings,
            "tools": strings,
            "ask": strings,
            "gate": { "type": "string", "enum": gates },
            "subagent": { "type": "string" },
            "estimate_minutes": { "type": "integer", "minimum": 1, "description": "Your estimate of the agent's working time for this substep in minutes, runs included." }
        },
        "required": ["id", "title", "kind", "depends_on"]
    });
    json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "title": { "type": "string", "maxLength": 120, "description": "Concise workflow title." },
                "kind": { "type": "string", "enum": kinds },
                "summary": { "type": "string", "description": "Short explanation of the workflow and assumptions." },
                "phases": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": plan::proposal::MAX_MAJOR_STEPS,
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "id": id,
                            "title": { "type": "string" },
                            "summary": { "type": "string" },
                            "substeps": {
                                "type": "array",
                                "minItems": 1,
                                "maxItems": plan::proposal::MAX_SUBSTEPS,
                                "items": substep
                            }
                        },
                        "required": ["id", "title", "substeps"]
                    }
                }
            },
            "required": ["title", "kind", "phases"]
    })
}

pub(super) fn propose(context: &Context, params: &Value) -> Value {
    let (Some(root), Some(card)) = (&context.project, &context.card) else {
        return tool_text("No card is attached to this session.", true);
    };
    let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
    let proposal: Proposal = match serde_json::from_value(arguments) {
        Ok(proposal) => proposal,
        Err(err) => return tool_text(&format!("Invalid workflow proposal: {err}"), true),
    };
    match plan::propose(root, card, &proposal) {
        Ok(_) => tool_text(
            "The workflow is saved for review. Stop here: the researcher will ask for changes or approve it in the studio.",
            false,
        ),
        Err(err) => tool_text(&format!("Assay could not save the workflow: {err}"), true),
    }
}

pub fn decision_tool_definition() -> Value {
    json!({
        "name": DECISION_TOOL,
        "description": DECISION_DESCRIPTION,
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "decision": { "type": "string", "description": "What you decided, in one sentence." },
                "reason": { "type": "string", "description": "Why: the evidence or constraint behind it." }
            },
            "required": ["decision", "reason"]
        }
    })
}

pub(super) fn record_decision(context: &Context, params: &Value) -> Value {
    let Some(root) = &context.project else {
        return tool_text("No project is attached to this session.", true);
    };
    let text = |field: &str| {
        params
            .pointer(&format!("/arguments/{field}"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let (decision, reason) = (text("decision"), text("reason"));
    if decision.is_empty() {
        return tool_text("Say what you decided.", true);
    }
    let entry = decisions::Entry {
        author: if crate::mcp_lead::is_lead(context) {
            decisions::Author::Lead
        } else {
            decisions::Author::Agent
        },
        task: context.card.as_deref(),
        what: &decision,
        why: Some(&reason),
    };
    match decisions::record(root, &entry) {
        Ok(()) => tool_text("Recorded in the decision log.", false),
        Err(err) => tool_text(
            &format!("Assay could not write the decision log: {err}"),
            true,
        ),
    }
}

pub fn blocked_tool_definition() -> Value {
    json!({
        "name": BLOCKED_TOOL,
        "description": BLOCKED_DESCRIPTION,
        "inputSchema": {
            "type": "object",
            "properties": { "reason": { "type": "string", "description": "What is missing or wrong, and what would unblock it." } },
            "required": ["reason"]
        }
    })
}

pub(super) fn blocked(context: &Context, params: &Value) -> Value {
    let (Some(root), Some(card)) = (&context.project, &context.card) else {
        return tool_text("No card is attached to this session.", true);
    };
    let reason = params
        .pointer("/arguments/reason")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match workflow::block(root, card, reason) {
        Ok(()) => tool_text(
            "The card is blocked and waits for the researcher. Stop working on it and explain the problem in your reply.",
            false,
        ),
        Err(err) => tool_text(&format!("Assay could not update the card: {err}"), true),
    }
}

pub(super) fn complete(context: &Context, params: &Value) -> Value {
    let (Some(root), Some(card)) = (&context.project, &context.card) else {
        return tool_text(
            "No card is attached to this session (RLAB_PROJECT/RLAB_CARD unset).",
            true,
        );
    };
    let step = params
        .pointer("/arguments/step")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let files: Vec<String> = params
        .pointer("/arguments/files")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .filter_map(Value::as_str)
                .map(|file| file.trim().to_string())
                .filter(|file| !file.is_empty())
                .collect()
        })
        .unwrap_or_default();
    match workflow::record_changed_files(root, card, step, &files) {
        Ok(problems) if !problems.is_empty() => {
            let listed = problems.join("; ");
            return tool_text(
                &format!("Fix the files list and call it again: {listed}."),
                true,
            );
        }
        Ok(_) => {}
        Err(err) => return tool_text(&format!("Assay could not record the files: {err}"), true),
    }
    match workflow::complete_step(root, card, step) {
        Ok(Ok(advanced)) => tool_text(&next_step_brief(root, card, &advanced), false),
        Ok(Err(refusal)) => tool_text(&format!("Step `{step}` is not complete: {refusal}."), true),
        Err(err) => tool_text(&format!("Assay could not update the card: {err}"), true),
    }
}

/// Tell the agent what the next step is and what it must produce.
pub(super) fn next_step_brief(
    root: &std::path::Path,
    card_id: &str,
    advanced: &Advanced,
) -> String {
    let lookup = Project::load(root).ok().and_then(|project| {
        let card = project.card(card_id)?.clone();
        let playbook: Playbook = project.playbook(&card).ok()?;
        let index = playbook.step_index(&advanced.next_step)?;
        Some((card, playbook.steps[index].clone()))
    });
    let Some((card, step)) = lookup else {
        return format!("Done. The card is now on step `{}`.", advanced.next_step);
    };
    let mut brief = format!(
        "Done. Next step `{}`: {}. {}",
        step.id, step.title, step.summary
    );
    if !step.produces.is_empty() {
        let files: Vec<String> = step
            .produces
            .iter()
            .map(|t| t.replace("{id}", &card.meta.id))
            .collect();
        brief.push_str(&format!(" Must produce: {}.", files.join(", ")));
    }
    if !step.ask.is_empty() {
        brief.push_str(&format!(
            " Ask the researcher with ask_user: {}.",
            step.ask.join("; ")
        ));
    }
    if step.kind == rlab_core::types::StepKind::Check {
        brief.push_str(" This is the checker's step: stop and wait for its verdict.");
    }
    brief
}

pub(super) fn ask(params: &Value) -> Value {
    let answer = params
        .pointer("/arguments/answer")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if answer.is_empty() {
        return tool_text(
            "No answer came back. Questions only work inside Assay studio; carry on without \
             deciding for the researcher, and note the open question in the card.",
            true,
        );
    }
    tool_text(&format!("The researcher answered: {answer}"), false)
}
