//! `rlab`: the command line the research agent, the checker and the researcher share.

mod mcp;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "rlab", version, about = "Traceable, gated AI-research work")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve rlab's agent tools (ask_user, complete_step) over MCP on stdio.
    /// Started by Claude Code.
    Mcp,
    /// Run the independent checker on a card waiting for review.
    /// Exits 0 on pass, 1 on fail, 2 if a checker could not run.
    Check {
        card: String,
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    /// Set up a research project here: Python package, research/ folders, rules skill.
    Init {
        #[arg(default_value = ".")]
        project: PathBuf,
    },
    /// Create a card. Kinds: experiment, finetune, eval, data, sweep, reproduce, feature, lit.
    New {
        kind: String,
        title: String,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    /// Rule packs: `list` what exists, `sync` them into the project's rules skill and AGENTS.md.
    Rules {
        #[command(subcommand)]
        action: RulesAction,
    },
}

#[derive(Subcommand)]
enum RulesAction {
    List {
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    Sync {
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Mcp => match mcp::serve(&mcp::Context::from_env()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("rlab: {err}");
                ExitCode::FAILURE
            }
        },
        Command::Check { card, project } => check(&project, &card),
        Command::Init { project } => report(init(&project)),
        Command::New {
            kind,
            title,
            parent,
            project,
        } => report(new_card(&project, &kind, &title, parent.as_deref())),
        Command::Rules { action } => report(rules(action)),
    }
}

/// Print a command's output, or its error, and pick the exit code.
fn report(outcome: Result<String, String>) -> ExitCode {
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

fn init(project: &std::path::Path) -> Result<String, String> {
    std::fs::create_dir_all(project).map_err(|err| err.to_string())?;
    let global = rlab_core::rules::global_dir();
    let created =
        rlab_core::scaffold::init(project, global.as_deref()).map_err(|err| err.to_string())?;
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

fn new_card(
    project: &std::path::Path,
    kind: &str,
    title: &str,
    parent: Option<&str>,
) -> Result<String, String> {
    let kind = rlab_core::card::Kind::ALL
        .into_iter()
        .find(|known| known.name() == kind)
        .ok_or_else(|| format!("unknown kind `{kind}`"))?;
    let card = rlab_core::scaffold::new_card(project, kind, title, parent)
        .map_err(|err| err.to_string())?;
    Ok(format!(
        "{} (playbook {}, step {})",
        card.meta.id, card.meta.playbook, card.meta.step
    ))
}

fn rules(action: RulesAction) -> Result<String, String> {
    let global = rlab_core::rules::global_dir();
    match action {
        RulesAction::List { project } => {
            let chosen =
                rlab_core::rules::project_packs(&project).map_err(|err| err.to_string())?;
            let lines: Vec<String> = rlab_core::rules::available(global.as_deref())
                .into_iter()
                .map(|name| {
                    let mark = if chosen.contains(&name) { "x" } else { " " };
                    format!("[{mark}] {name}")
                })
                .collect();
            Ok(lines.join("\n"))
        }
        RulesAction::Sync { project } => {
            let written = rlab_core::rules::sync(&project, global.as_deref())
                .map_err(|err| err.to_string())?;
            let lines: Vec<String> = written
                .iter()
                .map(|path| format!("  {}", path.display()))
                .collect();
            Ok(format!("Rules written to:\n{}", lines.join("\n")))
        }
    }
}

fn check(project: &std::path::Path, card: &str) -> ExitCode {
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
