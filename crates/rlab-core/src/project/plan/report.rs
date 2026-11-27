//! Plain-text reports on the approved workflow, for the project lead to read: where
//! every substep stands, and the details of one.

use std::fmt::Write as _;
use std::path::Path;

use super::store::{self, WorkflowManifest};
use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::trace::TraceEvent;

/// How many recent events a substep report shows.
const RECENT_EVENTS: usize = 15;

/// Every substep with its status, prerequisites still outstanding, and latest event.
pub fn workflow_status(root: &Path) -> Result<String> {
    let project = Project::load(root)?;
    let Some(manifest) = store::load_manifest(root)? else {
        return Ok("No workflow is approved yet.".to_string());
    };
    let done = manifest.completed(&project).len();
    let mut out = format!(
        "# {}\n\n{done} of {} substeps done.\n",
        manifest.proposal.title,
        manifest.tasks.len()
    );
    for major in &manifest.proposal.major_steps {
        let _ = write!(out, "\n## {}\n", major.title);
        for substep in &major.substeps {
            let _ = writeln!(out, "{}", substep_line(&project, &manifest, &substep.id));
        }
    }
    Ok(out)
}

fn substep_line(project: &Project, manifest: &WorkflowManifest, substep_id: &str) -> String {
    let Some(task) = manifest.task_of(substep_id) else {
        return format!("- `{substep_id}`: no task");
    };
    let Some(card) = project.card(task) else {
        return format!("- `{substep_id}`: task `{task}` is missing");
    };
    let waiting = manifest.waiting_on(project, substep_id);
    let mut line = format!(
        "- `{substep_id}` {}: {} (task `{task}`, step `{}`)",
        card.meta.title,
        card.meta.status.name(),
        card.meta.step
    );
    if !waiting.is_empty() {
        let _ = write!(line, "; waiting on {}", waiting.join(", "));
    }
    if let Ok(trace) = project.trace(task)
        && let Some(last) = trace.last()
    {
        let _ = write!(line, "; last: {}", last.label());
    }
    line
}

/// One substep (by substep id or task id): its request, recent events and latest check.
pub fn substep_details(root: &Path, which: &str) -> Result<String> {
    let project = Project::load(root)?;
    let manifest = store::load_manifest(root)?
        .ok_or_else(|| Error::Config("no workflow is approved yet".to_string()))?;
    let task = manifest
        .task_of(which)
        .map(str::to_string)
        .or_else(|| manifest.substep_of_task(which).map(|_| which.to_string()))
        .ok_or_else(|| Error::Config(format!("no substep or task called `{which}`")))?;
    let card = project
        .card(&task)
        .ok_or_else(|| Error::UnknownCard(task.clone()))?;
    let mut out = format!(
        "# {}\n\nTask `{task}` · status {} · step `{}`\n\n## Request\n{}\n",
        card.meta.title,
        card.meta.status.name(),
        card.meta.step,
        card.body.trim()
    );
    let trace = project.trace(&task)?;
    out.push_str("\n## Recent events\n");
    let start = trace.len().saturating_sub(RECENT_EVENTS);
    for event in &trace[start..] {
        let _ = writeln!(out, "- {}", event_line(event));
    }
    if let Some(record) = crate::checker::latest_record(root, &task)? {
        let verdict = if record.passed { "passed" } else { "failed" };
        let _ = write!(
            out,
            "\n## Latest check\nVerdict {:03} {verdict}: {}\nFull report: research/checks/{task}/{:03}.md\n",
            record.number,
            record.summary(),
            record.number
        );
    }
    Ok(out)
}

fn event_line(event: &TraceEvent) -> String {
    format!("[{}] {}", event.step, event.label())
}

#[cfg(test)]
mod tests {
    use super::super::approve::approve;
    use super::super::planning::start_planning;
    use super::super::proposal::tests::{proposal, substep};
    use super::*;

    fn approved(dir: &Path) -> WorkflowManifest {
        let planner = start_planning(dir, "Prepare data, then train").unwrap();
        let plan = proposal(vec![substep("data", &[]), substep("train", &["data"])]);
        let revision = store::save_draft(dir, &planner.meta.id, &plan).unwrap();
        approve(dir, &planner.meta.id, &revision).unwrap()
    }

    #[test]
    fn status_lists_every_substep_and_what_it_waits_on() {
        let dir = tempfile::tempdir().unwrap();
        approved(dir.path());
        let report = workflow_status(dir.path()).unwrap();
        assert!(report.contains("0 of 2 substeps done"));
        assert!(report.contains("`train` Do train"));
        assert!(report.contains("waiting on data"));
    }

    #[test]
    fn details_accept_a_substep_or_a_task_id() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = approved(dir.path());
        assert!(
            substep_details(dir.path(), "data")
                .unwrap()
                .contains("## Request")
        );
        let task = manifest.task_of("data").unwrap();
        assert!(substep_details(dir.path(), task).unwrap().contains(task));
        assert!(substep_details(dir.path(), "nope").is_err());
    }
}
