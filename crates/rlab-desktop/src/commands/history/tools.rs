//! Tool calls said by what they did: "Decision: …", "Ran a command", "Read budget.md".
//! Assay's own tools appear as the happening they record; the estimate tool is left out
//! because its Estimate event says the same.

use rlab_app::agents::live::{ASK_TOOL, BLOCKED_TOOL, COMPLETE_TOOL, PROPOSE_TOOL};
use rlab_core::project::trace::{TraceEvent, TraceKind};

use super::events::{Class, Context, EventFact, EventKind, EventTone, Item, Lookahead};
use super::text::{file_name, plain, step_phrase, tool_words, truncate, without_tool_prefixes};

// rlab-app keeps these two private (agents/summaries.rs); the names are Assay's MCP API.
const ETA_TOOL: &str = "mcp__rlab__update_eta";
const DECISION_TOOL: &str = "mcp__rlab__record_decision";

/// `None` when the call is shown by another event already.
pub fn present(
    event: &TraceEvent,
    tool: &str,
    summary: &str,
    later: &[TraceEvent],
    context: &Context,
    lookahead: &Lookahead,
) -> Option<Item> {
    match tool {
        ETA_TOOL => None,
        DECISION_TOOL => Some(decision(summary)),
        ASK_TOOL => asked(&event.step, summary, lookahead),
        COMPLETE_TOOL => completed(&event.step, summary, later, context),
        BLOCKED_TOOL => Some(blocked(summary)),
        PROPOSE_TOOL => Some(Item::new(
            Class::Milestone,
            EventKind::Decision,
            EventTone::Info,
            "Proposed a workflow".into(),
        )),
        "Bash" => Some(command(summary)),
        "Read" => Some(file_read(summary, context)),
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => {
            file_written(&event.step, tool, summary, context, lookahead)
        }
        _ => Some(other(tool, summary)),
    }
}

fn decision(summary: &str) -> Item {
    Item::new(
        Class::Milestone,
        EventKind::Decision,
        EventTone::Info,
        format!("Decision: {}", truncate(&plain(summary), 160)),
    )
    .facts(vec![EventFact::text("Decision", summary)])
}

/// The question event that follows says the same, with the answer.
fn asked(step: &str, summary: &str, lookahead: &Lookahead) -> Option<Item> {
    let asked = summary.trim_end_matches('…').trim();
    let recorded = lookahead
        .questions
        .iter()
        .any(|(at, text)| at == step && (text.starts_with(asked) || asked.starts_with(text)));
    if recorded {
        return None;
    }
    Some(
        Item::new(
            Class::Question,
            EventKind::You,
            EventTone::Warning,
            format!("Asked you: {}", truncate(&plain(summary), 140)),
        )
        .detail("Waiting for your answer")
        .facts(vec![EventFact::text("Question", summary)]),
    )
}

/// Shown only when the step did not finish: its Step done event says it when it did.
fn completed(step: &str, summary: &str, later: &[TraceEvent], context: &Context) -> Option<Item> {
    let finished = summary.strip_prefix("step ").unwrap_or(step).trim();
    let phrase = step_phrase(&context.step_title(finished));
    for event in later.iter().filter(|event| event.step == step) {
        match &event.kind {
            TraceKind::StepDone => return None,
            TraceKind::Gate { passed: false, .. } => {
                return Some(Item::new(
                    Class::Milestone,
                    EventKind::Step,
                    EventTone::Warning,
                    format!("Tried to finish {phrase}"),
                ));
            }
            TraceKind::StepEntered => break,
            _ => {}
        }
    }
    Some(Item::new(
        Class::Milestone,
        EventKind::Step,
        EventTone::Neutral,
        format!("Asked to finish {phrase}"),
    ))
}

fn blocked(summary: &str) -> Item {
    Item::new(
        Class::Milestone,
        EventKind::Blocked,
        EventTone::Danger,
        format!("Reported a blocker: {}", truncate(&plain(summary), 160)),
    )
    .facts(vec![EventFact::text("Reason", summary)])
}

fn command(summary: &str) -> Item {
    let mut item = Item::new(
        Class::Command,
        EventKind::Commands,
        EventTone::Neutral,
        "Ran a command".into(),
    )
    .detail(truncate(summary, 300))
    .facts(vec![EventFact::mono("Command", summary)]);
    item.detail_mono = true;
    item.entry = Some(truncate(summary, 400));
    item
}

fn file_read(summary: &str, context: &Context) -> Item {
    let short = context.path(summary);
    let mut item = Item::new(
        Class::FileRead,
        EventKind::Reads,
        EventTone::Neutral,
        format!("Read {}", file_name(&short)),
    )
    .detail(short.clone());
    item.detail_mono = true;
    item.entry = Some(short);
    item.file = context.local_file(summary);
    item
}

/// Left out when Assay recorded the file the call wrote (that event has its hash).
fn file_written(
    step: &str,
    tool: &str,
    summary: &str,
    context: &Context,
    lookahead: &Lookahead,
) -> Option<Item> {
    let short = context.path(summary);
    if lookahead
        .produced
        .contains(&(step.to_string(), short.clone()))
    {
        return None;
    }
    let verb = if tool == "Write" { "Wrote" } else { "Edited" };
    let file = context.local_file(summary);
    let mut item = Item::new(
        Class::FileWrite,
        EventKind::Files,
        EventTone::Neutral,
        format!("{verb} {}", file_name(&short)),
    )
    .detail(short.clone());
    item.detail_mono = true;
    item.entry = Some(short);
    item.file = file;
    Some(item)
}

/// A field of the JSON a summary sometimes is (`{"skill":"project-rules"}`).
fn json_field(summary: &str, key: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(summary).ok()?;
    value[key].as_str().map(str::to_string)
}

fn other(tool: &str, summary: &str) -> Item {
    let quiet = |title: String| Item::new(Class::Other, EventKind::Tool, EventTone::Neutral, title);
    match tool {
        "ToolSearch" => quiet("Loaded the tools it needs".into()),
        "TodoWrite" => quiet("Updated its to-do list".into()),
        "Skill" => {
            let skill = json_field(summary, "skill").unwrap_or_else(|| summary.to_string());
            // Skills Assay gives a session come from its own plugin, as `rlab:<skill>`.
            let name = skill.rsplit(':').next().unwrap_or(&skill);
            quiet(format!("Used the {name} skill"))
        }
        "Grep" | "Glob" => Item::new(
            Class::Other,
            EventKind::Reads,
            EventTone::Neutral,
            format!("Searched for {}", truncate(summary, 100)),
        ),
        "WebFetch" | "WebSearch" => {
            let target = json_field(summary, "url")
                .or_else(|| json_field(summary, "query"))
                .unwrap_or_else(|| summary.to_string());
            quiet(format!("Looked up {}", truncate(&target, 120)))
        }
        "Task" | "Agent" => Item::new(
            Class::Conversation,
            EventKind::Agent,
            EventTone::Agent,
            format!("Started a helper: {}", truncate(summary, 140)),
        ),
        _ if tool.starts_with("mcp__") => {
            quiet(format!("Used {}", tool_words(tool))).detail(without_tool_prefixes(summary))
        }
        _ => quiet(format!("Used {tool}")).detail(truncate(summary, 200)),
    }
}
