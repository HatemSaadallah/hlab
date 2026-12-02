//! The view builders against real temp projects, as the commands call them.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use hlab_app::workspace::Workspace;
use hlab_core::checker::verdict::{CheckRecord, CheckerResult, Finding, Verdict};
use hlab_core::project::card::Card;
use hlab_core::project::scaffold;
use hlab_core::project::trace::{self, TraceEvent, TraceKind};
use hlab_core::types::{Gate, GateState, Kind, Severity, Status};

use super::decisions::{DecisionFilter, LogAuthor, log_of};
use super::fold::TimelineFilter;
use super::review::{FindingSeverity, GateStatus, review_state, with_verdict};
use super::timeline::{snapshot, step_events_of, timeline_of};

fn project_with_card() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    scaffold::init(dir.path(), None).unwrap();
    let card = scaffold::new_card(dir.path(), Kind::Experiment, "LR warmup", None).unwrap();
    (dir, card.meta.id)
}

fn open(root: &Path, card_id: &str) -> Workspace {
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.select_card(card_id);
    workspace
}

fn append(root: &Path, card_id: &str, step: &str, kind: TraceKind) {
    let path = hlab_core::project::layout::traces_dir(root).join(format!("{card_id}.jsonl"));
    trace::append(&path, &TraceEvent::now(card_id, step, kind)).unwrap();
}

#[test]
fn the_timeline_titles_steps_from_the_playbook_and_counts_each_filter() {
    let (dir, card_id) = project_with_card();
    let first_step = open(dir.path(), &card_id).view.unwrap().nodes[0]
        .step_id
        .clone();
    for command in ["uv sync", "uv run pytest"] {
        let call = TraceKind::ToolCall {
            session: "s".into(),
            uuid: "u".into(),
            id: None,
            tool: "Bash".into(),
            summary: command.into(),
        };
        append(dir.path(), &card_id, &first_step, call);
    }
    let workspace = open(dir.path(), &card_id);
    let view = timeline_of(
        &snapshot(&workspace, &card_id).unwrap(),
        TimelineFilter::Key,
    );
    assert_eq!(view.card_title, "LR warmup");
    assert_eq!(view.events, 3);
    let playbook_title = &workspace.view.as_ref().unwrap().nodes[0].title;
    assert_eq!(&view.sections[0].title, playbook_title);
    let lines: Vec<&str> = view.sections[0]
        .lines
        .iter()
        .map(|l| l.title.as_str())
        .collect();
    assert_eq!(lines[0], "Ran 2 commands");
    let commands = view
        .filters
        .iter()
        .find(|chip| chip.filter == TimelineFilter::Commands);
    assert_eq!(commands.unwrap().count, 2);
}

#[test]
fn a_step_shows_its_latest_key_events_and_how_many_more() {
    let (dir, card_id) = project_with_card();
    let workspace = open(dir.path(), &card_id);
    let step = workspace.view.as_ref().unwrap().nodes[0].step_id.clone();
    for minutes_left in 0..8 {
        let estimate = TraceKind::Estimate {
            minutes_left,
            note: String::new(),
        };
        append(dir.path(), &card_id, &step, estimate);
    }
    let workspace = open(dir.path(), &card_id);
    let events = step_events_of(&snapshot(&workspace, &card_id).unwrap(), &step);
    assert_eq!(events.lines.len(), 6);
    assert_eq!(events.lines[0].title, "Estimated 7 min left");
    assert_eq!(events.more, 3);
}

#[test]
fn a_step_with_only_file_reads_says_so_instead_of_nothing() {
    let (dir, card_id) = project_with_card();
    let read = TraceKind::ToolCall {
        session: "s".into(),
        uuid: "u".into(),
        id: None,
        tool: "Read".into(),
        summary: "src/train.py".into(),
    };
    append(dir.path(), &card_id, "quiet", read);
    let workspace = open(dir.path(), &card_id);
    let events = step_events_of(&snapshot(&workspace, &card_id).unwrap(), "quiet");
    let titles: Vec<&str> = events
        .lines
        .iter()
        .map(|line| line.title.as_str())
        .collect();
    assert!(titles.is_empty(), "{titles:?}");
    assert_eq!(events.hidden, 1);
    assert_eq!(events.empty_note, "Only file reads and tool use so far.");
    let nothing = step_events_of(&snapshot(&workspace, &card_id).unwrap(), "no-such-step");
    assert_eq!(nothing.empty_note, "Nothing recorded for this step yet.");
}

fn save_card(root: &Path, card: &Card) {
    let path = hlab_core::project::layout::cards_dir(root).join(format!("{}.md", card.meta.id));
    std::fs::write(path, card.render().unwrap()).unwrap();
}

fn save_check(root: &Path, card_id: &str) {
    let finding = |severity, message: &str| Finding {
        severity,
        file: "budget.md".into(),
        line: Some(9),
        message: message.into(),
        suggested_fix: String::new(),
    };
    let record = CheckRecord {
        number: 1,
        card: card_id.into(),
        passed: false,
        results: vec![CheckerResult {
            checker: "codex".into(),
            passed: false,
            verdict: Verdict {
                verdict: "fail".into(),
                summary: "Only one condition was timed.".into(),
                findings: vec![
                    finding(Severity::Minor, "rounding"),
                    finding(Severity::Blocker, "no timing"),
                ],
            },
        }],
        reviewed: [("budget.md".to_string(), "abc".to_string())].into(),
    };
    let dir = hlab_core::checker::checks_dir(root, card_id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("001.json"),
        serde_json::to_string(&record).unwrap(),
    )
    .unwrap();
}

#[test]
fn review_shows_gates_and_the_latest_verdict_worst_finding_first() {
    let (dir, card_id) = project_with_card();
    let workspace = open(dir.path(), &card_id);
    let mut card = workspace
        .project
        .as_ref()
        .unwrap()
        .card(&card_id)
        .unwrap()
        .clone();
    card.meta.status = Status::Check;
    card.meta.gates.insert(Gate::G1, GateState::Fail(2));
    card.meta.gates.insert(Gate::G2, GateState::Pass);
    card.meta.gates.insert(Gate::G4, GateState::Fail(1));
    save_card(dir.path(), &card);
    save_check(dir.path(), &card_id);
    let workspace = open(dir.path(), &card_id);
    let view = with_verdict(review_state(&workspace, &card_id).unwrap(), dir.path());
    assert!(view.can_start && !view.checking);
    let gates: Vec<(&str, GateStatus)> = view
        .gates
        .iter()
        .map(|g| (g.id.as_str(), g.status))
        .collect();
    assert_eq!(
        gates,
        vec![
            ("G1", GateStatus::Failed),
            ("G2", GateStatus::Passed),
            ("G4", GateStatus::Failed)
        ]
    );
    assert_eq!(
        view.gates[0].failure.as_deref(),
        Some("Failed on attempt 2")
    );
    assert_eq!(view.gates[0].title, "Plan frozen before the run");
    assert_eq!(view.gates[2].failure.as_deref(), Some("Failed at check #1"));
    assert_eq!(view.gates[1].failure, None);
    let verdict = view.verdict.unwrap();
    assert_eq!(verdict.title, "Independent check #1 failed — 2 findings");
    assert_eq!((verdict.blockers, verdict.minors), (1, 1));
    assert_eq!(verdict.checkers[0].checker, "Codex");
    assert_eq!(
        verdict.checkers[0].findings[0].severity,
        FindingSeverity::Blocker
    );
    assert_eq!(verdict.reviewed, vec!["budget.md"]);
}

#[test]
fn review_without_a_check_has_no_verdict_and_cannot_start_while_planned() {
    let (dir, card_id) = project_with_card();
    let workspace = open(dir.path(), &card_id);
    let view = with_verdict(review_state(&workspace, &card_id).unwrap(), dir.path());
    assert!(view.verdict.is_none() && view.verdict_error.is_none());
    assert!(!view.can_start);
}

const LOG: &str = "# Decision log\n\n## 2026-11-27\n\n\
- 18:49 · researcher: Approved the workflow\n\
- 19:31 · agent `e0001-lr-warmup`: Fit the probe on the 20% split — because the paper does\n\n\
## 2026-11-28\n\n\
- 09:02 · hlab `e0001-lr-warmup`: Finished step `work`\n";

fn log_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("research")).unwrap();
    std::fs::write(dir.path().join("research/decision-log.md"), LOG).unwrap();
    dir
}

#[test]
fn the_log_is_grouped_by_day_newest_first_with_card_titles() {
    let dir = log_project();
    let titles = HashMap::from([("e0001-lr-warmup".to_string(), "LR warmup".to_string())]);
    let view = log_of(dir.path(), &titles, DecisionFilter::Everything, "").unwrap();
    assert!(view.exists);
    assert_eq!(view.path, "research/decision-log.md");
    let days: Vec<&str> = view.days.iter().map(|day| day.day.as_str()).collect();
    assert_eq!(days, vec!["2026-11-28", "2026-11-27"]);
    let agent = &view.days[1].entries[0];
    assert_eq!(agent.author, LogAuthor::Agent);
    assert_eq!(agent.task_title.as_deref(), Some("LR warmup"));
    assert_eq!(agent.why.as_deref(), Some("the paper does"));
    assert_eq!(view.days[1].entries[1].author, LogAuthor::You);
}

#[test]
fn filters_and_search_narrow_the_log_and_chips_count_what_matches() {
    let dir = log_project();
    let titles = HashMap::from([("e0001-lr-warmup".to_string(), "LR warmup".to_string())]);
    let choices = log_of(dir.path(), &titles, DecisionFilter::YourChoices, "").unwrap();
    assert_eq!((choices.shown, choices.total), (1, 3));
    let searched = log_of(dir.path(), &titles, DecisionFilter::Everything, "warmup").unwrap();
    assert_eq!(searched.shown, 2);
    let counts: Vec<u32> = searched.filters.iter().map(|chip| chip.count).collect();
    assert_eq!(counts, vec![2, 1, 0, 1]);
}

#[test]
fn a_date_the_log_repeats_further_down_still_gets_its_own_group() {
    let dir = tempfile::tempdir().unwrap();
    let merged = "# Decision log\n\n## 2026-11-27\n\n- 18:49 · researcher: One\n\n\
## 2026-11-28\n\n- 09:02 · researcher: Two\n\n\
## 2026-11-27\n\n- 20:00 · researcher: Three\n";
    std::fs::create_dir_all(dir.path().join("research")).unwrap();
    std::fs::write(dir.path().join("research/decision-log.md"), merged).unwrap();
    let view = log_of(dir.path(), &HashMap::new(), DecisionFilter::Everything, "").unwrap();
    let ids: std::collections::HashSet<&str> =
        view.days.iter().map(|day| day.id.as_str()).collect();
    assert_eq!(view.days.len(), 3);
    assert_eq!(ids.len(), 3);
}

#[test]
fn a_project_without_a_log_has_an_empty_one() {
    let dir = tempfile::tempdir().unwrap();
    let view = log_of(dir.path(), &HashMap::new(), DecisionFilter::Everything, "").unwrap();
    assert!(!view.exists && view.days.is_empty());
}
