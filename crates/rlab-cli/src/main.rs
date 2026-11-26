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
