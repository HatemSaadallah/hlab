use rlab_core::project::trace::{TraceEvent, TraceKind};

use super::super::events::present_all;
use super::super::fixture::{Fixture, at, said, tool, wrote};
use super::*;

fn view(trace: &[TraceEvent], filter: TimelineFilter) -> Vec<TimelineSection> {
    let fixture = Fixture::new();
    let context = fixture.context();
    let items = present_all(trace, &context);
    sections(trace, &items, filter, &context)
}

fn titles(section: &TimelineSection) -> Vec<&str> {
    section
        .lines
        .iter()
        .map(|line| line.title.as_str())
        .collect()
}

/// Work with a burst of files and commands, then the check, then work again.
fn trace() -> Vec<TraceEvent> {
    let runs = "research/experiments/r0010-smoke/runs/r5";
    vec![
        at(10, "work", TraceKind::StepEntered),
        said(20, "Launching both runs"),
        wrote(30, &format!("{runs}/log.txt")),
        wrote(31, &format!("{runs}/metrics.jsonl")),
        wrote(32, &format!("{runs}/log.txt")),
        tool(40, "Bash", "uv run pytest"),
        tool(41, "Read", "research/budget.md"),
        tool(42, "Bash", "uv run ruff check"),
        at(50, "work", TraceKind::StepDone),
        at(
            60,
            "check",
            TraceKind::Verdict {
                number: 1,
                passed: false,
                summary: "failed with 2 findings".into(),
            },
        ),
        said(70, "Fixing the finding"),
    ]
}

#[test]
fn sections_follow_the_steps_newest_first_with_rounds() {
    let sections = view(&trace(), TimelineFilter::Key);
    let heads: Vec<(&str, u32)> = sections
        .iter()
        .map(|section| (section.title.as_str(), section.round))
        .collect();
    assert_eq!(
        heads,
        vec![("Work", 2), ("Independent check", 1), ("Work", 1)]
    );
    assert_eq!((sections[2].from, sections[2].to), (10.0, 50.0));
}

#[test]
fn key_events_fold_files_and_commands_and_drop_reads() {
    let sections = view(&trace(), TimelineFilter::Key);
    let first_work = &sections[2];
    assert_eq!(
        titles(first_work),
        vec![
            "Finished the work step",
            "Ran 2 commands",
            "Wrote 2 files",
            "Agent: Launching both runs",
            "Started the work step",
        ]
    );
    let files = &first_work.lines[2];
    let names: Vec<&str> = files.items.iter().map(|item| item.text.as_str()).collect();
    assert_eq!(names, vec!["runs/r5/metrics.jsonl", "runs/r5/log.txt"]);
    assert_eq!(files.items[1].hint.as_deref(), Some("SHA-256 hash32"));
    assert_eq!((files.from, files.at), (Some(30.0), 32.0));
    let commands = &first_work.lines[1];
    assert_eq!(commands.items[1].text, "uv run ruff check");
}

#[test]
fn a_filter_about_one_kind_lists_each_and_hides_empty_steps() {
    let sections = view(&trace(), TimelineFilter::Commands);
    assert_eq!(sections.len(), 1);
    assert_eq!(titles(&sections[0]), vec!["Ran a command", "Ran a command"]);
    assert_eq!(
        sections[0].lines[0].detail.as_deref(),
        Some("uv run ruff check")
    );
}

#[test]
fn messages_show_only_what_was_said() {
    let sections = view(&trace(), TimelineFilter::Messages);
    let all: Vec<&str> = sections.iter().flat_map(titles).collect();
    assert_eq!(
        all,
        vec!["Agent: Fixing the finding", "Agent: Launching both runs"]
    );
}

#[test]
fn everything_keeps_reads_which_split_the_command_burst() {
    let sections = view(&trace(), TimelineFilter::Everything);
    let first_work = titles(&sections[2]);
    assert!(first_work.contains(&"Read budget.md"));
    assert_eq!(
        first_work
            .iter()
            .filter(|title| **title == "Ran a command")
            .count(),
        2
    );
}

#[test]
fn every_filter_has_a_label() {
    let labels: Vec<&str> = TimelineFilter::ALL.iter().map(|f| f.label()).collect();
    assert_eq!(
        labels,
        vec!["Key events", "Messages", "Commands", "Files", "Everything"]
    );
}
