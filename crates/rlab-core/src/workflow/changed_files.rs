//! Files an agent changed outside its file tools (a lock file from `uv add`, figures a
//! script wrote, a downloaded paper). Assay sees only what the file tools write, so the
//! agent names the rest when it completes a step; they then go into the substep's trace,
//! its commit and the checker's view like any other file it produced.

use std::path::{Component, Path};

use crate::error::Result;
use crate::project::Project;
use crate::project::trace::{self, TraceEvent, TraceKind};
use crate::util::hash::output_hashes;

/// Record `files` (project-relative) as produced by `card_id` on `step`. Returns why any
/// could not be, in which case nothing is recorded.
pub fn record_changed_files(
    root: &Path,
    card_id: &str,
    step: &str,
    files: &[String],
) -> Result<Vec<String>> {
    let problems: Vec<String> = files
        .iter()
        .filter_map(|file| problem(root, file).map(|why| format!("`{file}` {why}")))
        .collect();
    if !problems.is_empty() || files.is_empty() {
        return Ok(problems);
    }
    let project = Project::load(root)?;
    let trace_path = project.trace_path(card_id);
    for file in files {
        for (path, sha256) in output_hashes(root, file.trim_end_matches('/'))? {
            let event = TraceEvent::now(card_id, step, TraceKind::FileProduced { path, sha256 });
            trace::append(&trace_path, &event)?;
        }
    }
    Ok(Vec::new())
}

/// Why `file` cannot be claimed, if it cannot.
fn problem(root: &Path, file: &str) -> Option<&'static str> {
    let path = Path::new(file);
    if path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Some("must be a path inside the project, relative to its root");
    }
    let first = path
        .components()
        .next()
        .map(|part| part.as_os_str().to_string_lossy());
    if matches!(first.as_deref(), Some(".git" | ".rlab")) {
        return Some("is Assay's or git's own record, not your work");
    }
    if std::fs::symlink_metadata(root.join(path)).is_err() {
        return Some("does not exist; list only files that are there now");
    }
    None
}
