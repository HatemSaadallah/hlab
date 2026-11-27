//! Committing a substep's work on its own once it passes its independent check, and
//! pushing it, as `[git]` in `research/rlab.toml` asks.

use std::path::Path;

use rlab_core::git;
use rlab_core::project::{Project, decisions, settings};

/// With `auto_commit`, commit `task`'s own files; with `auto_push`, push them too. Each
/// commit and push is recorded in the decision log.
pub fn after_check_passed(root: &Path, task: &str) -> rlab_core::Result<()> {
    let settings = settings::load_git(root)?;
    if !settings.auto_commit || !git::is_repo(root) {
        return Ok(());
    }
    let project = Project::load(root)?;
    let title = project
        .card(task)
        .map_or(task, |card| card.meta.title.as_str());
    let message = format!("Finish substep: {title}\n\nTask {task} passed its independent check.");
    let Some(hash) = git::commit_task(&project, task, &message)? else {
        return Ok(());
    };
    decisions::event(
        root,
        Some(task),
        &format!("Committed the substep's work as {hash}"),
    )?;
    if settings.auto_push {
        git::push(root)?;
        decisions::event(root, Some(task), &format!("Pushed {hash}"))?;
    }
    Ok(())
}
