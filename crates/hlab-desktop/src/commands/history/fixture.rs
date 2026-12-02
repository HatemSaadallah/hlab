//! Traces and contexts for the presenter and folding tests.

use std::collections::HashMap;
use std::path::Path;

use hlab_core::checker::verdict::CheckRecord;
use hlab_core::project::trace::{TraceEvent, TraceKind};
use hlab_core::runs::record::RunRecord;

use super::events::{Context, StepInfo};

pub const CARD: &str = "r0010-smoke";

/// The maps a [`Context`] borrows.
#[derive(Default)]
pub struct Fixture {
    pub steps: HashMap<String, StepInfo>,
    pub runs: HashMap<String, RunRecord>,
    pub checks: HashMap<u32, CheckRecord>,
    pub targets: HashMap<String, String>,
}

impl Fixture {
    pub fn new() -> Fixture {
        let step = |title: &str, check| StepInfo {
            title: title.into(),
            check,
        };
        let steps = HashMap::from([
            ("work".to_string(), step("Work", false)),
            ("check".to_string(), step("Independent check", true)),
        ]);
        Fixture {
            steps,
            ..Fixture::default()
        }
    }

    pub fn context(&self) -> Context<'_> {
        Context {
            root: Path::new("/data/project"),
            card_id: CARD,
            home: Some(Path::new("/home/someone")),
            steps: &self.steps,
            runs: &self.runs,
            checks: &self.checks,
            targets: &self.targets,
        }
    }
}

pub fn at(seconds: u64, step: &str, kind: TraceKind) -> TraceEvent {
    TraceEvent {
        ts_ms: seconds * 1000,
        card: CARD.into(),
        step: step.into(),
        kind,
    }
}

pub fn tool(seconds: u64, name: &str, summary: &str) -> TraceEvent {
    at(
        seconds,
        "work",
        TraceKind::ToolCall {
            session: "s1".into(),
            uuid: format!("u{seconds}"),
            id: None,
            tool: name.into(),
            summary: summary.into(),
        },
    )
}

pub fn wrote(seconds: u64, path: &str) -> TraceEvent {
    at(
        seconds,
        "work",
        TraceKind::FileProduced {
            path: path.into(),
            sha256: format!("hash{seconds}"),
        },
    )
}

pub fn said(seconds: u64, text: &str) -> TraceEvent {
    at(
        seconds,
        "work",
        TraceKind::Message {
            session: "s1".into(),
            uuid: format!("u{seconds}"),
            role: hlab_core::project::trace::Role::Agent,
            summary: text.into(),
            text: None,
        },
    )
}
