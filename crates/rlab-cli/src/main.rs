//! `rlab`: the command line the research agent, the checker and the researcher share.

mod mcp;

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
    /// Serve rlab's agent tools (ask_user) over MCP on stdio. Started by Claude Code.
    Mcp,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let outcome = match cli.command {
        Command::Mcp => mcp::serve(&mcp::Context::from_env()),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("rlab: {err}");
            ExitCode::FAILURE
        }
    }
}
