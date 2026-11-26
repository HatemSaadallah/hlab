# rlab

A desktop studio, written in Rust, for running coding agents on AI research work:
experiments, fine-tuning, evaluation, data preparation and papers.

Each piece of work is a card that follows a playbook. The playbook's steps, gates and
checker verdicts are drawn as a flow you can trace, and every step is recorded in plain
files in the research repo. A separate checker agent has to pass a card before it
counts as done.

Status: early development.

![rlab studio](docs/studio.png)

## Try the demo

```sh
CARGO_INCREMENTAL=0 cargo build
./target/debug/rlab-gui examples/demo
```

Click a card on the board to see its flow, a step to filter its trace, and a marker on
the timeline to jump to that event.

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

- `crates/rlab-core`: project format, cards, playbooks, traces, gates, agent driver, checker
- `crates/rlab-cli`: the `rlab` command (`check`, and `mcp` for the agent's tools)
- `crates/rlab-gui`: the studio (egui)
- `crates/egui_term`: vendored terminal widget (MIT, from Harzu/egui_term)

## Build

```sh
CARGO_INCREMENTAL=0 cargo build
```

Licence: MIT.
