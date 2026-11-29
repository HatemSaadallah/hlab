//! `rlab`: the command line the research agent, the checker and the researcher share.

mod actions;
mod harness;
mod hub;
mod mcp;
mod mcp_lead;
mod research;
mod review;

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
    /// Serve Assay's agent tools (ask_user, complete_step) over MCP on stdio.
    /// Started by Claude Code.
    Mcp,
    /// Run the independent checker on a card waiting for review.
    /// Exits 0 on pass, 1 on fail, 2 if a checker could not run.
    Check {
        card: String,
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    /// Accept a run's files that changed after it ended (the researcher only).
    AcceptRun {
        card: String,
        run: String,
        /// Why these files can be trusted.
        #[arg(long)]
        reason: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Have the checker review a card's plan before its full run (a few minutes).
    ReviewPlan {
        card: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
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
        /// `local`, a target from targets.toml, or `hf` for Hugging Face Jobs.
        #[arg(long, default_value = "local")]
        target: String,
        /// Hugging Face hardware, e.g. `a10g-small` (`hf jobs hardware` lists them);
        /// the researcher's default if left out.
        #[arg(long)]
        flavor: Option<String>,
        /// The most hours a Hugging Face run may take (it is stopped then).
        #[arg(long)]
        max_hours: Option<f64>,
        /// The researcher approved this Hugging Face run's cost (ask them first).
        #[arg(long)]
        approved: bool,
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
    /// Bundle the project for others to check: code, runs, claims and a report.
    Package {
        /// The archive to write (.tar.gz).
        #[arg(long, default_value = "reproducibility.tar.gz")]
        out: PathBuf,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Claims for the write-up.
    Claims {
        #[command(subcommand)]
        action: ClaimsAction,
    },
    /// Data checks for data cards.
    Data {
        #[command(subcommand)]
        action: DataAction,
    },
    /// Presentations: render a deck card's slides.md to the formats in its brief.
    Deck {
        #[command(subcommand)]
        action: DeckAction,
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
        #[arg(long, value_parser = actions::parse_method)]
        method: rlab_core::runs::vram::Method,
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
    /// Offline harness weakness mining and candidate-diff guardrails.
    Harness {
        #[command(subcommand)]
        action: HarnessAction,
    },
}

#[derive(Subcommand)]
pub enum MetricsAction {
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
        #[arg(long, value_parser = actions::parse_agg, default_value = "last")]
        agg: rlab_core::runs::metrics::Agg,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Mean ± std of a metric for every child card of a sweep.
    Aggregate {
        sweep: String,
        #[arg(long)]
        metric: String,
        #[arg(long, value_parser = actions::parse_agg, default_value = "last")]
        agg: rlab_core::runs::metrics::Agg,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
}

#[derive(Subcommand)]
enum ClaimsAction {
    /// Write every claim, checked again now, as LaTeX macros (`\assayclaim{card}{claim}`)
    /// or JSON, so the write-up takes its numbers from checked claims.
    Export {
        /// `tex` or `json`.
        #[arg(long, default_value = "tex")]
        format: String,
        /// Where to write it; standard output if left out.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Sign a claim off for the write-up (the researcher only).
    Sign {
        card: String,
        claim: String,
        /// What you checked.
        #[arg(long)]
        note: Option<String>,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Take back a sign-off.
    Withdraw {
        card: String,
        claim: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Have another analyst compute a card's claims independently from its runs.
    SecondOpinion {
        card: String,
        /// A checker from rlab.toml; the first configured one if left out.
        #[arg(long)]
        analyst: Option<String>,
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
enum DeckAction {
    Render {
        #[arg(env = "RLAB_CARD")]
        card: String,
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
    List {
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
    Test {
        name: String,
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum RulesAction {
    List {
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    Sync {
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
}

#[derive(Subcommand)]
enum HarnessAction {
    /// Mine raw traces and checker verdicts in a project for recurring harness failures.
    Mine {
        #[arg(long, env = "RLAB_PROJECT", default_value = ".")]
        project: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Verify a candidate harness git diff stays inside the mutable allowlist and prompt budget.
    CheckDiff {
        #[arg(long, default_value = "HEAD")]
        base: String,
        #[arg(long, default_value_t = rlab_core::agent::harness_guard::MAX_PROMPT_GROWTH_RATIO)]
        max_growth: f64,
        #[arg(long, default_value = ".")]
        repo: PathBuf,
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
        Command::Check { card, project } => actions::check(&project, &card),
        Command::Init { project } => actions::report(actions::init(&project)),
        Command::New {
            kind,
            title,
            parent,
            project,
        } => actions::report(actions::new_card(
            &project,
            &kind,
            &title,
            parent.as_deref(),
        )),
        Command::Rules { action } => actions::report(actions::rules(action)),
        Command::Run {
            card,
            smoke,
            target,
            flavor,
            max_hours,
            approved,
            project,
        } => {
            let hf = research::HfChoice {
                flavor,
                max_hours,
                approved,
            };
            actions::report(research::run(&project, &card, &target, smoke, hf))
        }
        Command::Runs { card, project } => actions::report(research::runs(&project, &card)),
        Command::Logs {
            card,
            run,
            lines,
            project,
        } => actions::report(research::logs(&project, &card, &run, lines)),
        Command::Cancel { card, run, project } => {
            actions::report(research::cancel(&project, &card, &run))
        }
        Command::Metrics { action } => actions::report(actions::metrics(action)),
        Command::Package { out, project } => actions::report(
            rlab_core::project::package::build(&project, &out).map_err(|err| err.to_string()),
        ),
        Command::Claims {
            action:
                ClaimsAction::Export {
                    format,
                    out,
                    project,
                },
        } => actions::report(research::export_claims(&project, &format, out.as_deref())),
        Command::Claims {
            action:
                ClaimsAction::Sign {
                    card,
                    claim,
                    note,
                    project,
                },
        } => actions::report(review::sign(&project, &card, &claim, note.as_deref())),
        Command::Claims {
            action:
                ClaimsAction::Withdraw {
                    card,
                    claim,
                    project,
                },
        } => actions::report(review::withdraw(&project, &card, &claim)),
        Command::Claims {
            action:
                ClaimsAction::SecondOpinion {
                    card,
                    analyst,
                    project,
                },
        } => actions::report(review::second_opinion(&project, &card, analyst.as_deref())),
        Command::AcceptRun {
            card,
            run,
            reason,
            project,
        } => actions::report(review::accept_run(&project, &card, &run, &reason)),
        Command::ReviewPlan { card, project } => {
            actions::report(review::review_plan(&project, &card))
        }
        Command::Data { action } => actions::report(match action {
            DataAction::Hash { files } => research::data_hash(&files),
            DataAction::SplitCheck { files } => research::split_check(&files),
            DataAction::Pull { source, project } => {
                hub::pull(&project, &source, rlab_core::types::Asset::Dataset)
            }
            DataAction::Search { query, kaggle } => {
                hub::search(&query, rlab_core::types::Asset::Dataset, kaggle)
            }
            DataAction::List { project } => hub::list(&project),
        }),
        Command::Deck { action } => actions::report(match action {
            DeckAction::Render { card, project } => actions::deck_render(&project, &card),
        }),
        Command::Model { action } => actions::report(match action {
            ModelAction::Pull { source, project } => {
                hub::pull(&project, &source, rlab_core::types::Asset::Model)
            }
            ModelAction::Search { query } => {
                hub::search(&query, rlab_core::types::Asset::Model, false)
            }
        }),
        Command::VramEstimate {
            params,
            method,
            batch,
            seq_len,
            gpu_gb,
            no_checkpointing,
        } => actions::report(research::vram(&research::VramArgs {
            params,
            method,
            batch,
            seq_len,
            gpu_gb,
            no_checkpointing,
        })),
        Command::Env { project } => actions::report(research::env(&project)),
        Command::Budget { action } => actions::report(match action {
            BudgetAction::Show { card, project } => research::budget_show(&project, &card),
            BudgetAction::Set {
                card,
                hours,
                project,
            } => research::budget_set(&project, &card, hours),
        }),
        Command::Targets { action } => actions::report(match action {
            TargetsAction::List { project } => research::targets_list(&project),
            TargetsAction::Test { name, project } => research::targets_test(&project, &name),
        }),
        Command::Harness { action } => actions::report(
            match action {
                HarnessAction::Mine { project, json } => harness::mine(&project, json),
                HarnessAction::CheckDiff {
                    base,
                    max_growth,
                    repo,
                } => harness::check_diff(&repo, &base, max_growth),
            }
            .map_err(|err| err.to_string()),
        ),
    }
}
