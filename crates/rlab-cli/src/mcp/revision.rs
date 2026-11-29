//! `submit_revision`: how a revision planner hands in its change to the approved
//! workflow. Assay checks it against the workflow and saves it for the researcher's review.

use rlab_core::project::plan::revision::{self, RevisionProposal};
use rlab_core::types::Verdict;
use serde_json::{Value, json};

use super::tools::workflow_schema;
use super::{Context, tool_text};

pub const SUBMIT_REVISION_TOOL: &str = "submit_revision";

const DESCRIPTION: &str = "Submit or revise your proposed change to the approved workflow. \
Give the whole workflow after the change (kept and redone substeps keep their ids), exactly \
one verdict for every substep the approved workflow has (keep, redo with a change note, \
replace with the new substeps that replace it, or remove), and any additions to the \
project's AGENTS.md or CLAUDE.md. Assay works out which later substeps go out of date. It \
saves the change as a draft; nothing changes until the researcher approves it in the studio.";

pub fn submit_revision_tool_definition() -> Value {
    let verdicts: Vec<&str> = Verdict::ALL.iter().map(|verdict| verdict.name()).collect();
    json!({
        "name": SUBMIT_REVISION_TOOL,
        "description": DESCRIPTION,
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "summary": { "type": "string", "description": "What changes and why, for the researcher." },
                "workflow": workflow_schema(),
                "verdicts": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "substep": { "type": "string", "description": "A substep id of the approved workflow." },
                            "verdict": { "type": "string", "enum": verdicts },
                            "reason": { "type": "string", "description": "Why. For redo, exactly what its agent must change." },
                            "replaced_by": { "type": "array", "items": { "type": "string" }, "description": "For replace: the new substep ids that replace it." }
                        },
                        "required": ["substep", "verdict"]
                    }
                },
                "rules": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "file": { "type": "string", "description": "AGENTS.md or CLAUDE.md, relative to the project." },
                            "change": { "type": "string", "description": "What changes, in one sentence." },
                            "text": { "type": "string", "description": "The Markdown added to the end of the file." }
                        },
                        "required": ["file", "change", "text"]
                    }
                }
            },
            "required": ["summary", "workflow", "verdicts"]
        }
    })
}

pub fn submit_revision(context: &Context, params: &Value) -> Value {
    let (Some(root), Some(card)) = (&context.project, &context.card) else {
        return tool_text("No card is attached to this session.", true);
    };
    let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
    let proposal: RevisionProposal = match serde_json::from_value(arguments) {
        Ok(proposal) => proposal,
        Err(err) => return tool_text(&format!("Invalid revision: {err}"), true),
    };
    match revision::propose_revision(root, card, &proposal) {
        Ok(_) => tool_text(
            "The change is saved for review. Stop here: the researcher will ask for changes or approve it in the studio.",
            false,
        ),
        Err(err) => tool_text(&format!("Assay could not save the change: {err}"), true),
    }
}
