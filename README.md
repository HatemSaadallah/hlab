# rlab

A desktop studio, written in Rust, for running coding agents on AI research work:
experiments, fine-tuning, evaluation, data preparation and papers.

Each piece of work is a card that follows a playbook. The playbook's steps, gates and
checker verdicts are drawn as a flow you can trace, and every step is recorded in plain
files in the research repo. A separate checker agent has to pass a card before it
counts as done.

Status: early development.

![rlab studio](docs/studio.png)

![Runs tab](docs/studio-runs.png)

## Start a project

```sh
CARGO_INCREMENTAL=0 cargo build
./target/debug/rlab init ~/research/my-study      # uv Python package, research/ folders, rules
./target/debug/rlab-gui ~/research/my-study       # or: ./target/debug/rlab-gui examples/demo
```

`rlab init` creates a `src/` uv package (Pydantic config loader, metrics writer, tests),
`research/rlab.toml`, and the project rules skill. Your rule packs live in
`~/.config/rlab/rules/`; the first run fills `my-rules.md` from the Python and
working-style sections of `~/.codex/AGENTS.md`.

## How work flows

1. A card follows a playbook (`assets/playbooks/*.toml`): experiment, finetune, eval,
   data, sweep, reproduce, feature or lit.
2. **Start agent** runs Claude Code on your subscription for that card. The agent works
   one step at a time and calls `complete_step` when it is done; rlab checks the step's
   required files and gates before the card moves on. Pre-registration (G1) freezes the
   plan, and the lint gate (G3) refuses the card if frozen files changed.
3. Decisions that belong to you (budget, metric, base model, dataset, licence) come up
   as questions in the agent panel. Tools that need permission ask you there too.
4. The last step belongs to the checker. `rlab check <card>` (or the studio, which runs
   it automatically) asks Codex, Claude or your own command to review the card
   read-only. A pass marks the card done; a fail sends it back with the findings in
   `research/checks/<card>/NNN.md`.
5. Every step, message, tool call, file, answer, gate and verdict is appended to
   `research/traces/<card>.jsonl`.

If your plan's usage limit runs out, the agent panel offers to switch model, switch the
session to an API key (billed, stored outside the project), or snooze until the limit
resets.

### Commands

| Command | What it does |
|---|---|
| `rlab init [dir]` | Set up a research project |
| `rlab new <kind> "<title>" [--parent <sweep>]` | Create a card |
| `rlab run <card> [--smoke] [--target <name>]` | Start `run.sh` detached, locally, over SSH or on Slurm |
| `rlab runs <card>` / `rlab logs <card> <run>` / `rlab cancel <card> <run>` | Follow runs |
| `rlab metrics summary <card> <run>` | Last, min and max of every metric |
| `rlab metrics ci <card> --metric m` | Mean, std and bootstrap 95% CI across runs |
| `rlab metrics aggregate <sweep> --metric m` | Mean ± std per child of a sweep |
| `rlab data hash <files>` / `rlab data split-check <files>` | Data card hashes; split overlap |
| `rlab vram-estimate --params 1.1e9 --method qlora` | Will it fit on the GPU? |
| `rlab budget show|set <card> [hours]` | GPU-hour budget (agents need your approval to set it) |
| `rlab env` | What a run records about the environment |
| `rlab targets list|test <name>` | Compute targets from `~/.config/rlab/targets.toml` |
| `rlab rules list|sync` | Rule packs for the project |
| `rlab check <card>` | Run the checker |

### Safeguards against known research-agent failures

Recent work on AI research agents (2025-2026) reports agents that cherry-pick seeds,
quote numbers from the wrong run, peek at test data, substitute synthetic data when real
data is missing, and overclaim. rlab answers these mechanically where it can:

- The plan (question, hypothesis, baseline, config, run script) is approved by you and
  then frozen; the lint gate refuses the card if frozen files change.
- Results are `claims:` that rlab recomputes from the run's metrics. Citing one run while
  other runs used the same config is refused as cherry-picking.
- Every run is recorded with its config hash and environment; the checker sees all of
  them, including failed ones, along with the trace and the frozen plan.
- The agent can report a card as blocked instead of improvising around missing data.
- GPU-hour budgets warn at 50% and 90% and stop new runs when used up; only you extend them.
- Research subagents (data auditor, eval runner, literature reviewer, VRAM planner, code
  reviewer) are available to the card's agent.

### Checker settings (`research/rlab.toml`)

```toml
[check]
checkers = ["codex"]   # several checkers can review the same card
policy = "all"         # all | any | majority

[checkers.codex]
backend = "codex"      # codex | claude | command
model = "gpt-5.5"      # optional
rubric = "research/checkers/strict.md"   # optional extra instructions
```

## Layout

```
crates/
  rlab-core/src/        the library everything else uses
    project/            Project, cards, playbooks, traces, flows, scaffold, settings, rules
    workflow/           completing steps and their gates; claims; the code gate
    agent/              Claude Code in stream-json mode: protocol, sessions, prompt, subagents
    checker/            the independent checker (Checker trait: Codex, Claude, command)
    runs/               runs and targets (Runner trait: local, SSH, Slurm), metrics, budgets, GPU, VRAM
    data/               Hugging Face and Kaggle (HubClient trait), the table loader, data checks
    deck/               presentation briefs, slide parsing and rendering
    git.rs  error.rs
  rlab-cli/src/         the `rlab` command and `rlab mcp` (the agent's tools)
  rlab-gui/src/         the studio (egui)
    ui/                 design system: theme, icons, components, prompt box, ToolWindow trait
    workspace/          top bar, project switcher, board, new card
    flow/               flow canvas, trace timeline, step inspector
    agent/              agent panel, live sessions, questions, usage limits
    review/  runs/  data/  git/  deck/  settings/
  egui_term/            vendored terminal widget (MIT, from Harzu/egui_term)
assets/                 playbooks, rule packs, project template, prompts, fonts, deck renderer
docs/design.md          the studio's design system
```

## In the studio

- **Projects:** create or open from the project menu or the welcome screen; recent projects are remembered.
- **Prompt box:** type what the agent should do; it starts the card's agent if needed.
- **Settings:** agent model, effort and permissions, compute targets and rule packs, saved in the project (`research/rlab.toml`, `research/targets.toml`) and committed with **Commit settings** so they sync. API keys stay personal in `~/.config/rlab`.
- **Claude sign-in** and **usage limits**: sign in from Settings → Agent; when the limit is reached, choose snooze, another model, or an API key.
- **Git:** changes, diffs, staging, commit, push and pull. Commits never credit an AI co-author (sessions disable it, the studio strips it, and new projects get a commit-msg hook).
- **Data & models:** a table viewer with column statistics, Hugging Face and Kaggle search and pull, and a provenance record in `research/data.toml`.
- **Playbooks:** edit every step of every playbook for the project.
- **Decks:** a Deck card turns results into PPTX, PDF or HTML slides to a brief.

## Build

```sh
CARGO_INCREMENTAL=0 cargo build
```

Licence: MIT.
