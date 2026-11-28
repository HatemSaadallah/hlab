//! One trace event in plain language: what kind of thing happened, how it went, a title a
//! researcher understands, and the details behind it. Timeline and the step event list
//! both start from [`present_all`].

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rlab_core::checker::verdict::CheckRecord;
use rlab_core::project::trace::{Role, TraceEvent, TraceKind};
use rlab_core::runs::record::RunRecord;
use rlab_core::types::{Gate, RunKind, Severity};
use serde::Serialize;

use super::text::{minutes, plain, short_path, step_phrase, truncate, without_tool_prefixes};
use super::tools;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum EventKind {
    Step,
    Check,
    Gate,
    Run,
    Agent,
    /// The researcher: a question to them, their answer or message.
    You,
    Decision,
    Files,
    Commands,
    Reads,
    Estimate,
    Tool,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum EventTone {
    Neutral,
    Accent,
    Agent,
    Success,
    Warning,
    Danger,
    Info,
}

/// One labelled fact shown when an event is opened.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EventFact {
    pub label: String,
    pub value: String,
    pub mono: bool,
    pub tone: Option<EventTone>,
}

impl EventFact {
    pub fn text(label: &str, value: impl Into<String>) -> EventFact {
        EventFact {
            label: label.to_string(),
            value: value.into(),
            mono: false,
            tone: None,
        }
    }

    pub fn mono(label: &str, value: impl Into<String>) -> EventFact {
        EventFact {
            mono: true,
            ..EventFact::text(label, value)
        }
    }
}

/// Which filters an item belongs to, and whether it folds into a burst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Steps, gates, checks, runs, decisions, estimates.
    Milestone,
    /// What an agent or the researcher said.
    Conversation,
    Question,
    Command,
    FileWrite,
    FileRead,
    /// Tool use that says little on its own (loading tools, searching).
    Other,
}

/// One presented event, before filtering and folding.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub index: usize,
    pub at: f64,
    pub step: String,
    pub class: Class,
    pub kind: EventKind,
    pub tone: EventTone,
    pub title: String,
    pub detail: Option<String>,
    pub detail_mono: bool,
    pub facts: Vec<EventFact>,
    /// The file or command this item adds to a folded burst.
    pub entry: Option<String>,
    /// More about the entry, shown on hover (a file's hash).
    pub entry_hint: Option<String>,
}

impl Item {
    pub fn new(class: Class, kind: EventKind, tone: EventTone, title: String) -> Item {
        Item {
            index: 0,
            at: 0.0,
            step: String::new(),
            class,
            kind,
            tone,
            title,
            detail: None,
            detail_mono: false,
            facts: Vec::new(),
            entry: None,
            entry_hint: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Item {
        let detail = detail.into();
        self.detail = (!detail.trim().is_empty()).then_some(detail);
        self
    }

    pub fn facts(mut self, facts: Vec<EventFact>) -> Item {
        self.facts = facts;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepInfo {
    pub title: String,
    /// The independent checker's step.
    pub check: bool,
}

/// What presenting needs besides the trace itself.
pub struct Context<'a> {
    pub root: &'a Path,
    pub card_id: &'a str,
    pub home: Option<&'a Path>,
    pub steps: &'a HashMap<String, StepInfo>,
    pub runs: &'a HashMap<String, RunRecord>,
    pub checks: &'a HashMap<u32, CheckRecord>,
}

impl Context<'_> {
    pub fn step_title(&self, step: &str) -> String {
        self.steps.get(step).map_or_else(
            || {
                let mut chars = step.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            },
            |info| info.title.clone(),
        )
    }

    pub fn is_check_step(&self, step: &str) -> bool {
        self.steps.get(step).is_some_and(|info| info.check)
    }

    pub fn path(&self, path: &str) -> String {
        short_path(path, self.root, self.card_id, self.home)
    }
}

/// Facts the presenter looks ahead for, so duplicates of one happening show once.
pub struct Lookahead {
    /// (step, path) of every recorded file, so the tool call that wrote it is not shown too.
    pub produced: HashSet<(String, String)>,
    /// Question texts, so the tool call that asked one is not shown beside it.
    pub questions: Vec<(String, String)>,
}

impl Lookahead {
    fn of(trace: &[TraceEvent], context: &Context) -> Lookahead {
        let mut produced = HashSet::new();
        let mut questions = Vec::new();
        for event in trace {
            match &event.kind {
                TraceKind::FileProduced { path, .. } => {
                    produced.insert((event.step.clone(), context.path(path)));
                }
                TraceKind::Question { text, .. } => {
                    questions.push((event.step.clone(), text.clone()));
                }
                _ => {}
            }
        }
        Lookahead {
            produced,
            questions,
        }
    }
}

/// Every event worth showing, oldest first. Duplicates (the tool call behind an estimate,
/// a question or a recorded file) are left out.
pub fn present_all(trace: &[TraceEvent], context: &Context) -> Vec<Item> {
    let lookahead = Lookahead::of(trace, context);
    trace
        .iter()
        .enumerate()
        .filter_map(|(index, event)| {
            let later = &trace[index + 1..];
            let mut item = present(event, later, context, &lookahead)?;
            item.index = index;
            item.at = event.ts_ms as f64 / 1000.0;
            item.step = event.step.clone();
            item.title = without_tool_prefixes(&item.title);
            item.detail = item.detail.map(|detail| without_tool_prefixes(&detail));
            Some(item)
        })
        .collect()
}

fn present(
    event: &TraceEvent,
    later: &[TraceEvent],
    context: &Context,
    lookahead: &Lookahead,
) -> Option<Item> {
    let step = event.step.as_str();
    Some(match &event.kind {
        TraceKind::StepEntered => step_entered(step, context),
        TraceKind::StepDone => step_done(step, context),
        TraceKind::Message {
            session,
            uuid,
            role,
            summary,
            ..
        } => message(*role, summary).facts(session_facts(session, uuid)),
        TraceKind::ToolCall {
            session,
            uuid,
            tool,
            summary,
        } => tools::present(event, tool, summary, later, context, lookahead)?
            .with_session(session, uuid),
        TraceKind::FileProduced { path, sha256 } => file_produced(path, sha256, context),
        TraceKind::Gate {
            gate,
            passed,
            reasons,
        } => gate_line(gate, *passed, reasons),
        TraceKind::Verdict {
            number,
            passed,
            summary,
        } => verdict(*number, *passed, summary, context.checks.get(number)),
        TraceKind::Question { text, answer } => question(text, answer.as_deref()),
        TraceKind::RunStarted { run, target } => run_started(run, target, context.runs.get(run)),
        TraceKind::RunFinished { run, exit_code } => {
            run_finished(run, *exit_code, event.ts_ms, context.runs.get(run))
        }
        TraceKind::Estimate { minutes_left, note } => estimate(*minutes_left, note),
    })
}

impl Item {
    fn with_session(mut self, session: &str, uuid: &str) -> Item {
        self.facts.extend(session_facts(session, uuid));
        self
    }
}

fn session_facts(session: &str, uuid: &str) -> Vec<EventFact> {
    vec![
        EventFact::mono("Session", session),
        EventFact::mono("Message", uuid),
    ]
}

fn step_entered(step: &str, context: &Context) -> Item {
    let title = if context.is_check_step(step) {
        "Independent check started".to_string()
    } else {
        format!("Started {}", step_phrase(&context.step_title(step)))
    };
    Item::new(Class::Milestone, EventKind::Step, EventTone::Accent, title)
}

fn step_done(step: &str, context: &Context) -> Item {
    let title = if context.is_check_step(step) {
        "Independent check finished".to_string()
    } else {
        format!("Finished {}", step_phrase(&context.step_title(step)))
    };
    Item::new(Class::Milestone, EventKind::Step, EventTone::Success, title)
}

fn message(role: Role, summary: &str) -> Item {
    let text = truncate(&plain(summary), 160);
    let (kind, tone, who) = match role {
        Role::Agent => (EventKind::Agent, EventTone::Agent, "Agent"),
        Role::User => (EventKind::You, EventTone::Accent, "You"),
        Role::Checker => (EventKind::Check, EventTone::Info, "Checker"),
    };
    Item::new(Class::Conversation, kind, tone, format!("{who}: {text}"))
}

fn file_produced(path: &str, sha256: &str, context: &Context) -> Item {
    let short = context.path(path);
    let mut item = Item::new(
        Class::FileWrite,
        EventKind::Files,
        EventTone::Neutral,
        format!("Wrote {}", super::text::file_name(&short)),
    )
    .detail(short.clone())
    .facts(vec![
        EventFact::mono("File", path),
        EventFact::mono("SHA-256", sha256),
    ]);
    item.detail_mono = true;
    item.entry = Some(short);
    item.entry_hint = Some(format!("SHA-256 {sha256}"));
    item
}

/// What passing each gate means, finishing the sentence "Gate G2 passed — …".
pub fn gate_meaning(gate: Gate) -> &'static str {
    match gate {
        Gate::G0 => "the step's starting files are filled in",
        Gate::G1 => "the plan is frozen before the run",
        Gate::G2 => "the run succeeded and wrote its metrics",
        Gate::G3 => "frozen files are unchanged and the claims recompute",
        Gate::G4 => "the independent check approved the work",
        Gate::G5 => "a re-run matched within tolerance",
    }
}

pub fn parse_gate(id: &str) -> Option<Gate> {
    Gate::ALL.into_iter().find(|gate| gate.id() == id)
}

fn gate_line(gate: &str, passed: bool, reasons: &[String]) -> Item {
    let facts = reasons
        .iter()
        .map(|reason| EventFact::text("Reason", reason.clone()))
        .collect();
    if passed {
        let title = match parse_gate(gate) {
            Some(known) => format!("Gate {gate} passed — {}", gate_meaning(known)),
            None => format!("Gate {gate} passed"),
        };
        return Item::new(Class::Milestone, EventKind::Gate, EventTone::Success, title)
            .facts(facts);
    }
    Item::new(
        Class::Milestone,
        EventKind::Gate,
        EventTone::Danger,
        format!("Gate {gate} failed"),
    )
    .detail(reasons.join("; "))
    .facts(facts)
}

pub fn severity_tone(severity: Severity) -> EventTone {
    match severity {
        Severity::Blocker => EventTone::Danger,
        Severity::Major => EventTone::Warning,
        Severity::Minor => EventTone::Neutral,
    }
}

pub fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Blocker => "Blocker",
        Severity::Major => "Major",
        Severity::Minor => "Minor",
    }
}

/// "failed with 2 findings" → 2, for verdicts whose record is gone.
fn findings_in_summary(summary: &str) -> Option<usize> {
    let words: Vec<&str> = summary.split_whitespace().collect();
    let at = words.iter().position(|word| word.starts_with("finding"))?;
    words.get(at.checked_sub(1)?)?.parse().ok()
}

fn verdict(number: u32, passed: bool, summary: &str, record: Option<&CheckRecord>) -> Item {
    let findings = record.map_or_else(
        || findings_in_summary(summary).unwrap_or(0),
        |record| {
            record
                .results
                .iter()
                .map(|r| r.verdict.findings.len())
                .sum()
        },
    );
    let outcome = if passed { "passed" } else { "failed" };
    let mut title = format!("Independent check #{number} {outcome}");
    if findings > 0 || !passed {
        title.push_str(&format!(
            " — {}",
            super::text::count(findings, "finding", "findings")
        ));
    }
    let tone = if passed {
        EventTone::Success
    } else {
        EventTone::Danger
    };
    let mut item = Item::new(Class::Milestone, EventKind::Check, tone, title);
    if let Some(record) = record {
        let first = record
            .results
            .first()
            .map(|result| result.verdict.summary.as_str());
        item = item
            .detail(truncate(first.unwrap_or_default(), 220))
            .facts(verdict_facts(record));
    }
    item
}

fn verdict_facts(record: &CheckRecord) -> Vec<EventFact> {
    let mut facts = Vec::new();
    for result in &record.results {
        let outcome = if result.passed { "Passed" } else { "Failed" };
        facts.push(EventFact {
            tone: Some(if result.passed {
                EventTone::Success
            } else {
                EventTone::Danger
            }),
            ..EventFact::text(
                &super::review::checker_name(&result.checker),
                format!("{outcome}: {}", result.verdict.summary),
            )
        });
        for finding in &result.verdict.findings {
            let place = finding.line.map_or(finding.file.clone(), |line| {
                format!("{}:{line}", finding.file)
            });
            facts.push(EventFact {
                tone: Some(severity_tone(finding.severity)),
                ..EventFact::text(
                    &format!("{} · {place}", severity_word(finding.severity)),
                    finding.message.clone(),
                )
            });
        }
    }
    facts
}

fn question(text: &str, answer: Option<&str>) -> Item {
    let title = format!("Asked you: {}", truncate(&plain(text), 140));
    let mut facts = vec![EventFact::text("Question", text)];
    let (tone, detail) = match answer {
        Some(answer) => {
            facts.push(EventFact::text("You answered", answer));
            (
                EventTone::Accent,
                format!("You answered: {}", plain(answer)),
            )
        }
        None => (EventTone::Warning, "Waiting for your answer".to_string()),
    };
    Item::new(Class::Question, EventKind::You, tone, title)
        .detail(detail)
        .facts(facts)
}

pub fn run_kind_word(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Smoke => "smoke",
        RunKind::Full => "full",
    }
}

fn run_started(run: &str, target: &str, record: Option<&RunRecord>) -> Item {
    let mut title = format!("Started run {run}");
    let mut facts = vec![EventFact::text("Target", target)];
    if let Some(record) = record {
        title.push_str(&format!(" ({})", run_kind_word(record.kind)));
    }
    title.push_str(&format!(" on {target}"));
    if let Some(job) = record.and_then(|record| record.job_id.as_deref()) {
        title.push_str(&format!(" · Slurm job {job}"));
        facts.push(EventFact::mono("Slurm job", job));
    }
    if let Some(dir) = record.and_then(|record| record.remote_dir.as_deref()) {
        facts.push(EventFact::mono("Remote folder", dir));
    }
    Item::new(Class::Milestone, EventKind::Run, EventTone::Accent, title).facts(facts)
}

fn run_finished(run: &str, exit_code: i32, ended_ms: u64, record: Option<&RunRecord>) -> Item {
    let took = record
        .map(|record| ended_ms.saturating_sub(record.started_ms) / 60_000)
        .map(|spent| format!("after {}", minutes(spent as u32)));
    let (tone, title) = if exit_code == 0 {
        (EventTone::Success, format!("Run {run} ended (exit 0)"))
    } else {
        (
            EventTone::Danger,
            format!("Run {run} failed (exit {exit_code})"),
        )
    };
    Item::new(Class::Milestone, EventKind::Run, tone, title).detail(took.unwrap_or_default())
}

fn estimate(minutes_left: u32, note: &str) -> Item {
    Item::new(
        Class::Milestone,
        EventKind::Estimate,
        EventTone::Neutral,
        format!("Estimated {} left", minutes(minutes_left)),
    )
    .detail(plain(note))
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;
