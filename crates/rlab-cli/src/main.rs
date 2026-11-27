//! `rlab`: the command line the research agent, the checker and the researcher share.

mod hub;
mod mcp;
mod research;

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
    /// Start the card's run.sh, detached, on a target (default: this machine).
    Run {
        #[arg(env = "RLAB_CARD")]
        card: String,
        #[arg(long)]
        smoke: bool,
        #[arg(long, default_value = "local")]
        target: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// List the card's runs and their state.
    Runs {
        #[arg(env = "RLAB_CARD")]
        card: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Show the end of a run's log.
    Logs {
        card: String,
        run: String,
        #[arg(long, default_value_t = 60)]
        lines: usize,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Stop a running run.
    Cancel {
        card: String,
        run: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Statistics from metrics.jsonl.
    Metrics {
        #[command(subcommand)]
        action: MetricsAction,
    },
    /// Data checks for data cards.
    Data {
        #[command(subcommand)]
        action: DataAction,
    },
    /// Models from Hugging Face.
    Model {
        #[command(subcommand)]
        action: ModelAction,
    },
    /// Estimate GPU memory for a fine-tune before running it.
    VramEstimate {
        /// Parameter count, e.g. 1.1e9.
        #[arg(long)]
        params: f64,
        #[arg(long, value_parser = parse_method)]
        method: rlab_core::vram::Method,
        #[arg(long, default_value_t = 4.0)]
        batch: f64,
        #[arg(long, default_value_t = 1024.0)]
        seq_len: f64,
        #[arg(long, default_value_t = 8.0)]
        gpu_gb: f64,
        #[arg(long)]
        no_checkpointing: bool,
    },
    /// Print the environment a run would record (git, GPU, uv.lock).
    Env {
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// The card's GPU-hour budget. `set` needs the researcher's approval when an agent runs it.
    Budget {
        #[command(subcommand)]
        action: BudgetAction,
    },
    /// Compute targets from ~/.config/rlab/targets.toml.
    Targets {
        #[command(subcommand)]
        action: TargetsAction,
    },
}

#[derive(Subcommand)]
enum MetricsAction {
    /// Last, min and max of every metric in one run.
    Summary {
        card: String,
        run: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Mean, std and bootstrap 95% CI of a metric across the card's successful runs.
    Ci {
        card: String,
        #[arg(long)]
        metric: String,
        #[arg(long, value_parser = parse_agg, default_value = "last")]
        agg: rlab_core::runs::metrics::Agg,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Mean ± std of a metric for every child card of a sweep.
    Aggregate {
        sweep: String,
        #[arg(long)]
        metric: String,
        #[arg(long, value_parser = parse_agg, default_value = "last")]
        agg: rlab_core::runs::metrics::Agg,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
}

#[derive(Subcommand)]
enum DataAction {
    /// sha256 and distinct row count of each file, for data cards.
    Hash { files: Vec<PathBuf> },
    /// Fail if splits share rows (exact duplicates).
    SplitCheck { files: Vec<PathBuf> },
    /// Download a dataset (hf:<owner>/<name> or kaggle:<owner>/<name>) into data/ and record it.
    Pull {
        source: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Search datasets on Hugging Face (default) or Kaggle.
    Search {
        query: String,
        #[arg(long)]
        kaggle: bool,
    },
    /// Datasets and models pulled into this project, with revision and licence.
    List {
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
}

#[derive(Subcommand)]
enum ModelAction {
    /// Download a model (hf:<owner>/<name>) into models/ and record it.
    Pull {
        source: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Search models on Hugging Face.
    Search { query: String },
}

#[derive(Subcommand)]
enum BudgetAction {
    Show {
        #[arg(env = "RLAB_CARD")]
        card: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    Set {
        card: String,
        hours: f64,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
}

#[derive(Subcommand)]
enum TargetsAction {
    List,
    Test { name: String },
}

fn parse_method(text: &str) -> Result<rlab_core::vram::Method, String> {
    match text {
        "full" => Ok(rlab_core::vram::Method::Full),
        "lora" => Ok(rlab_core::vram::Method::Lora),
        "qlora" => Ok(rlab_core::vram::Method::Qlora),
        _ => Err("method must be full, lora or qlora".to_string()),
    }
}

fn parse_agg(text: &str) -> Result<rlab_core::runs::metrics::Agg, String> {
    use rlab_core::runs::metrics::Agg;
    match text {
        "last" => Ok(Agg::Last),
        "min" => Ok(Agg::Min),
        "max" => Ok(Agg::Max),
        "mean" => Ok(Agg::Mean),
        _ => Err("agg must be last, min, max or mean".to_string()),
    }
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
        Command::Run {
            card,
            smoke,
            target,
            project,
        } => report(research::run(&project, &card, &target, smoke)),
        Command::Runs { card, project } => report(research::runs(&project, &card)),
        Command::Logs {
            card,
            run,
            lines,
            project,
        } => report(research::logs(&project, &card, &run, lines)),
        Command::Cancel { card, run, project } => report(research::cancel(&project, &card, &run)),
        Command::Metrics { action } => report(metrics(action)),
        Command::Data { action } => report(match action {
            DataAction::Hash { files } => research::data_hash(&files),
            DataAction::SplitCheck { files } => research::split_check(&files),
            DataAction::Pull { source, project } => {
                hub::pull(&project, &source, rlab_core::sources::Asset::Dataset)
            }
            DataAction::Search { query, kaggle } => {
                hub::search(&query, rlab_core::sources::Asset::Dataset, kaggle)
            }
            DataAction::List { project } => hub::list(&project),
        }),
        Command::Model { action } => report(match action {
            ModelAction::Pull { source, project } => {
                hub::pull(&project, &source, rlab_core::sources::Asset::Model)
            }
            ModelAction::Search { query } => {
                hub::search(&query, rlab_core::sources::Asset::Model, false)
            }
        }),
        Command::VramEstimate {
            params,
            method,
            batch,
            seq_len,
            gpu_gb,
            no_checkpointing,
        } => report(research::vram(&research::VramArgs {
            params,
            method,
            batch,
            seq_len,
            gpu_gb,
            no_checkpointing,
        })),
        Command::Env { project } => report(research::env(&project)),
        Command::Budget { action } => report(match action {
            BudgetAction::Show { card, project } => research::budget_show(&project, &card),
            BudgetAction::Set {
                card,
                hours,
                project,
            } => research::budget_set(&project, &card, hours),
        }),
        Command::Targets { action } => report(match action {
            TargetsAction::List => research::targets_list(),
            TargetsAction::Test { name } => research::targets_test(&name),
        }),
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

fn metrics(action: MetricsAction) -> Result<String, String> {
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
