//! Handlers for the project-level commands: check, init, new, rules, metrics, deck.

use std::process::ExitCode;

use crate::research;
use crate::{MetricsAction, RulesAction};

pub fn check(project: &std::path::Path, card: &str) -> ExitCode {
    match rlab_core::checker::run_check(project, card) {
        Ok(record) => {
            println!("{}", record.markdown());
            if record.passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(err) => {
            eprintln!("rlab: {err}");
            ExitCode::from(2)
        }
    }
}

pub fn init(project: &std::path::Path) -> Result<String, String> {
    std::fs::create_dir_all(project).map_err(|err| err.to_string())?;
    let global = rlab_core::project::rules::global_dir();
    let created = rlab_core::project::scaffold::init(project, global.as_deref())
        .map_err(|err| err.to_string())?;
    let lines: Vec<String> = created
        .iter()
        .map(|path| format!("  {}", path.display()))
        .collect();
    Ok(format!(
        "Set up {}:\n{}",
        project.display(),
        lines.join("\n")
    ))
}

pub fn new_card(
    project: &std::path::Path,
    kind: &str,
    title: &str,
    parent: Option<&str>,
) -> Result<String, String> {
    let kind = rlab_core::project::card::Kind::ALL
        .into_iter()
        .find(|known| known.name() == kind)
        .ok_or_else(|| format!("unknown kind `{kind}`"))?;
    let card = rlab_core::project::scaffold::new_card(project, kind, title, parent)
        .map_err(|err| err.to_string())?;
    Ok(format!(
        "{} (playbook {}, step {})",
        card.meta.id, card.meta.playbook, card.meta.step
    ))
}

pub fn rules(action: RulesAction) -> Result<String, String> {
    let global = rlab_core::project::rules::global_dir();
    match action {
        RulesAction::List { project } => {
            let chosen = rlab_core::project::rules::project_packs(&project)
                .map_err(|err| err.to_string())?;
            let lines: Vec<String> = rlab_core::project::rules::available(global.as_deref())
                .into_iter()
                .map(|name| {
                    let mark = if chosen.contains(&name) { "x" } else { " " };
                    format!("[{mark}] {name}")
                })
                .collect();
            Ok(lines.join("\n"))
        }
        RulesAction::Sync { project } => {
            let written = rlab_core::project::rules::sync(&project, global.as_deref())
                .map_err(|err| err.to_string())?;
            let lines: Vec<String> = written
                .iter()
                .map(|path| format!("  {}", path.display()))
                .collect();
            Ok(format!("Rules written to:\n{}", lines.join("\n")))
        }
    }
}

pub fn metrics(action: MetricsAction) -> Result<String, String> {
    match action {
        MetricsAction::Summary { card, run, project } => research::summary(&project, &card, &run),
        MetricsAction::Ci {
            card,
            metric,
            agg,
            project,
        } => research::ci(&project, &card, &metric, agg),
        MetricsAction::Aggregate {
            sweep,
            metric,
            agg,
            project,
        } => research::aggregate(&project, &sweep, &metric, agg),
    }
}

pub fn deck_render(project: &std::path::Path, card: &str) -> Result<String, String> {
    match rlab_core::deck::render(project, card).map_err(|err| err.to_string())? {
        Ok(files) => {
            let lines: Vec<String> = files
                .iter()
                .map(|file| format!("  {}", file.display()))
                .collect();
            Ok(format!("Rendered:\n{}", lines.join("\n")))
        }
        Err(problems) => Err(format!(
            "fix these before rendering:\n- {}",
            problems.join("\n- ")
        )),
    }
}

/// Print a command's output, or its error, and pick the exit code.
pub fn report(outcome: Result<String, String>) -> ExitCode {
    match outcome {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("rlab: {err}");
            ExitCode::FAILURE
        }
    }
}

pub fn parse_method(text: &str) -> Result<rlab_core::runs::vram::Method, String> {
    match text {
        "full" => Ok(rlab_core::runs::vram::Method::Full),
        "lora" => Ok(rlab_core::runs::vram::Method::Lora),
        "qlora" => Ok(rlab_core::runs::vram::Method::Qlora),
        _ => Err("method must be full, lora or qlora".to_string()),
    }
}

pub fn parse_agg(text: &str) -> Result<rlab_core::runs::metrics::Agg, String> {
    use rlab_core::runs::metrics::Agg;
    match text {
        "last" => Ok(Agg::Last),
        "min" => Ok(Agg::Min),
        "max" => Ok(Agg::Max),
        "mean" => Ok(Agg::Mean),
        _ => Err("agg must be last, min, max or mean".to_string()),
    }
}
