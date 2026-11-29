use rlab_core::checker::verdict::{CheckRecord, CheckerResult, Finding, Verdict};
use rlab_core::project::trace::{Role, TraceEvent, TraceKind};
use rlab_core::runs::record::RunRecord;
use rlab_core::types::{RunKind, Severity};

use super::super::fixture::{CARD, Fixture, at, tool, wrote};
use super::*;

fn titles(trace: &[TraceEvent], fixture: &Fixture) -> Vec<String> {
    present_all(trace, &fixture.context())
        .into_iter()
        .map(|item| item.title)
        .collect()
}

#[test]
fn the_estimate_tool_call_is_hidden_behind_its_estimate() {
    let trace = vec![
        tool(1, "mcp__rlab__update_eta", "{\"minutes_left\":90}"),
        at(
            2,
            "work",
            TraceKind::Estimate {
                minutes_left: 90,
                note: "Laptop timing, then the **HPC** question".into(),
            },
        ),
    ];
    let items = present_all(&trace, &Fixture::new().context());
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Estimated 1 h 30 min left");
    assert_eq!(
        items[0].detail.as_deref(),
        Some("Laptop timing, then the HPC question")
    );
    assert_eq!(items[0].kind, EventKind::Estimate);
}

#[test]
fn a_passed_gate_says_what_it_means() {
    let gate = TraceKind::Gate {
        gate: "G2".into(),
        passed: true,
        reasons: vec![],
    };
    let items = present_all(&[at(1, "work", gate)], &Fixture::new().context());
    assert_eq!(
        items[0].title,
        "Gate G2 passed — the run succeeded and wrote its metrics"
    );
    assert_eq!(items[0].tone, EventTone::Success);
}

#[test]
fn a_failed_gate_shows_its_reasons() {
    let gate = TraceKind::Gate {
        gate: "G1".into(),
        passed: false,
        reasons: vec!["seed missing".into(), "no metric".into()],
    };
    let item = &present_all(&[at(1, "work", gate)], &Fixture::new().context())[0];
    assert_eq!(item.title, "Gate G1 failed");
    assert_eq!(item.detail.as_deref(), Some("seed missing; no metric"));
    assert_eq!(item.facts.len(), 2);
    assert_eq!(item.tone, EventTone::Danger);
}

fn failed_check() -> CheckRecord {
    let finding = |severity, line, message: &str| Finding {
        severity,
        file: "research/budget.md".into(),
        line: Some(line),
        message: message.into(),
        suggested_fix: "Time the other conditions".into(),
    };
    CheckRecord {
        number: 1,
        card: CARD.into(),
        passed: false,
        results: vec![CheckerResult {
            checker: "codex".into(),
            passed: false,
            verdict: Verdict {
                verdict: "fail".into(),
                summary: "Only LPL was timed.".into(),
                findings: vec![
                    finding(Severity::Major, 91, "Only LPL was timed"),
                    finding(Severity::Minor, 49, "Losses differ in the third decimal"),
                ],
            },
        }],
        reviewed: Default::default(),
    }
}

#[test]
fn a_failed_check_counts_its_findings_and_lists_them() {
    let mut fixture = Fixture::new();
    fixture.checks.insert(1, failed_check());
    let verdict = TraceKind::Verdict {
        number: 1,
        passed: false,
        summary: "failed with 2 findings".into(),
    };
    let item = &present_all(&[at(1, "check", verdict)], &fixture.context())[0];
    assert_eq!(item.title, "Independent check #1 failed — 2 findings");
    assert_eq!(item.detail.as_deref(), Some("Only LPL was timed."));
    let labels: Vec<&str> = item.facts.iter().map(|fact| fact.label.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            "Codex",
            "Major · research/budget.md:91",
            "Minor · research/budget.md:49"
        ]
    );
}

#[test]
fn a_check_without_its_record_reads_the_count_from_the_summary() {
    let verdict = TraceKind::Verdict {
        number: 3,
        passed: false,
        summary: "failed with 1 findings".into(),
    };
    let item = &present_all(&[at(1, "check", verdict)], &Fixture::new().context())[0];
    assert_eq!(item.title, "Independent check #3 failed — 1 finding");
}

#[test]
fn an_answered_question_shows_once_with_its_answer() {
    let text = "Set up the HPC or keep timing on the laptop?";
    let trace = vec![
        tool(1, "mcp__rlab__ask_user", text),
        at(
            2,
            "work",
            TraceKind::Question {
                text: text.into(),
                answer: Some("Set up the HPC (Recommended)".into()),
            },
        ),
    ];
    let items = present_all(&trace, &Fixture::new().context());
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, format!("Asked you: {text}"));
    assert_eq!(
        items[0].detail.as_deref(),
        Some("You answered: Set up the HPC (Recommended)")
    );
    assert_eq!(items[0].kind, EventKind::You);
}

#[test]
fn a_question_not_yet_recorded_waits_for_an_answer() {
    let items = present_all(
        &[tool(1, "mcp__rlab__ask_user", "Which login?")],
        &Fixture::new().context(),
    );
    assert_eq!(items[0].title, "Asked you: Which login?");
    assert_eq!(items[0].detail.as_deref(), Some("Waiting for your answer"));
    assert_eq!(items[0].tone, EventTone::Warning);
}

#[test]
fn rlab_tools_appear_as_what_they_did() {
    let trace = vec![
        tool(1, "mcp__rlab__record_decision", "Use the hpc-nour login"),
        tool(
            2,
            "ToolSearch",
            "{\"query\":\"select:mcp__rlab__update_eta\"}",
        ),
        tool(3, "mcp__github__create_issue", "{\"title\":\"x\"}"),
        tool(4, "Skill", "{\"skill\":\"project-rules\"}"),
        tool(5, "Skill", "{\"skill\":\"rlab:test-driven-development\"}"),
    ];
    assert_eq!(
        titles(&trace, &Fixture::new()),
        vec![
            "Decision: Use the hpc-nour login",
            "Loaded the tools it needs",
            "Used create issue",
            "Used the project-rules skill",
            "Used the test-driven-development skill",
        ]
    );
}

#[test]
fn finishing_a_step_shows_once() {
    let gate = TraceKind::Gate {
        gate: "G2".into(),
        passed: true,
        reasons: vec![],
    };
    let trace = vec![
        tool(1, "mcp__rlab__complete_step", "step work"),
        at(2, "work", gate),
        at(3, "work", TraceKind::StepDone),
    ];
    assert_eq!(
        titles(&trace, &Fixture::new()),
        vec![
            "Gate G2 passed — the run succeeded and wrote its metrics",
            "Finished the work step",
        ]
    );
}

#[test]
fn a_finish_the_gate_refused_is_a_try() {
    let gate = TraceKind::Gate {
        gate: "G2".into(),
        passed: false,
        reasons: vec!["no metrics.jsonl".into()],
    };
    let trace = vec![
        tool(1, "mcp__rlab__complete_step", "step work"),
        at(2, "work", gate),
    ];
    assert_eq!(
        titles(&trace, &Fixture::new())[0],
        "Tried to finish the work step"
    );
}

#[test]
fn check_steps_read_as_the_independent_check() {
    let trace = vec![
        at(1, "check", TraceKind::StepEntered),
        at(2, "check", TraceKind::StepDone),
    ];
    assert_eq!(
        titles(&trace, &Fixture::new()),
        vec!["Independent check started", "Independent check finished"]
    );
}

#[test]
fn agent_messages_lose_their_markdown() {
    let message = TraceKind::Message {
        session: "s1".into(),
        uuid: "u1".into(),
        role: Role::Agent,
        summary: "I fixed the epoch count at **E = 625** in `budget.md`".into(),
        text: None,
    };
    let item = &present_all(&[at(1, "work", message)], &Fixture::new().context())[0];
    assert_eq!(
        item.title,
        "Agent: I fixed the epoch count at E = 625 in budget.md"
    );
    assert_eq!(item.facts[0].label, "Session");
}

fn hpc_run() -> RunRecord {
    RunRecord {
        run: "r4".into(),
        card: CARD.into(),
        kind: RunKind::Full,
        target: "hpc-nour".into(),
        started_ms: 1_000,
        job_id: Some("797791".into()),
        remote_dir: None,
        environment: serde_json::Value::Null,
        config_hash: None,
        workflow_revision: 1,
    }
}

#[test]
fn runs_say_where_they_ran_and_how_they_ended() {
    let mut fixture = Fixture::new();
    fixture.runs.insert("r4".into(), hpc_run());
    fixture
        .targets
        .insert("hpc-nour".into(), "Nour's HPC".into());
    let started = TraceKind::RunStarted {
        run: "r4".into(),
        target: "hpc-nour".into(),
    };
    let ended = TraceKind::RunFinished {
        run: "r4".into(),
        exit_code: 0,
    };
    let items = present_all(
        &[at(1, "work", started), at(5_401, "work", ended)],
        &fixture.context(),
    );
    assert_eq!(items[0].title, "Started full run r4 on Nour's HPC");
    assert_eq!(items[0].detail.as_deref(), Some("Slurm job 797791"));
    assert_eq!(items[1].title, "Full run r4 succeeded after 1 h 30 min");
    assert_eq!(items[1].detail.as_deref(), Some("on Nour's HPC"));
    assert_eq!(items[1].facts[0].value, "Nour's HPC · hpc-nour");
}

#[test]
fn a_failed_run_is_a_danger() {
    let ended = TraceKind::RunFinished {
        run: "r2".into(),
        exit_code: 2,
    };
    let item = &present_all(&[at(1, "work", ended)], &Fixture::new().context())[0];
    assert_eq!(item.title, "Run r2 failed (exit code 2)");
    assert_eq!(item.tone, EventTone::Danger);
}

#[test]
fn a_write_rlab_recorded_shows_as_the_file_with_a_short_path() {
    let path = "research/experiments/r0010-smoke/run.sh";
    let trace = vec![tool(1, "Write", path), wrote(2, path)];
    let items = present_all(&trace, &Fixture::new().context());
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Wrote run.sh");
    assert_eq!(items[0].entry.as_deref(), Some("run.sh"));
    assert_eq!(items[0].class, Class::FileWrite);
}
