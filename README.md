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
CARGO_INCREMENTAL=0 cargo run -p rlab-gui -- examples/demo
```

Click a card on the board to see its flow, a step to filter its trace, and a marker on
the timeline to jump to that event.

## Layout

- `crates/rlab-core`: project format, cards, playbooks, traces, gates
- `crates/rlab-gui`: the studio (egui)
- `crates/egui_term`: vendored terminal widget (MIT, from Harzu/egui_term)

## Build

```sh
CARGO_INCREMENTAL=0 cargo build
```

Licence: MIT.
