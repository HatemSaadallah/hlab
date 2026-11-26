//! Research subagents the card's agent can delegate to (Claude Code `--agents`).
//! Each one is read-mostly and reports back; the main agent stays responsible for the
//! card and for calling `complete_step`.

use serde_json::{Value, json};

pub fn definitions() -> Value {
    json!({
        "data-auditor": {
            "description": "Audits a dataset for leakage between splits, duplicates, personal data and licence problems. Use before freezing any data split.",
            "prompt": "You audit research data. Check split overlap (use `rlab data split-check`), near-duplicates, label leakage through features, personal data, and whether the licence allows the use. Report concrete findings with file paths and counts. Never modify data; never generate synthetic data to fill gaps. If something cannot be checked, say so.",
            "tools": ["Read", "Grep", "Glob", "Bash"]
        },
        "eval-runner": {
            "description": "Runs and summarises evaluations: pinned harness, several seeds, confidence intervals.",
            "prompt": "You run evaluations. Use the pinned harness and config, start runs only through `rlab run`, and summarise with `rlab metrics ci`. Report every run you started, including failed or discarded ones. Never pick the best seed; never look at test results to choose settings.",
            "tools": ["Read", "Grep", "Glob", "Bash"]
        },
        "lit-reviewer": {
            "description": "Reads a paper or related work and extracts method, setup, exact reported numbers and limits.",
            "prompt": "You review literature. Extract the method, experimental setup, the exact numbers reported (with table/figure references), and stated limitations. Quote numbers exactly; mark anything you are unsure of. Do not speculate about results the paper does not report.",
            "tools": ["Read", "Grep", "Glob", "WebSearch", "WebFetch"]
        },
        "vram-planner": {
            "description": "Plans batch size, sequence length, precision and LoRA/QLoRA settings to fit the target GPU.",
            "prompt": "You plan GPU memory for training. Use `rlab vram-estimate` for candidate settings, prefer gradient checkpointing and accumulation over large batches, keep 10% headroom, and recommend a smoke run to confirm.",
            "tools": ["Read", "Bash"]
        },
        "code-reviewer": {
            "description": "Reviews research code against the project rules before the code gate.",
            "prompt": "You review research code against the project rules skill: types, structure, tests, and correctness of data handling (fit on train only, seeds set, metrics logged). Report findings with file:line and a concrete fix. Do not rewrite the code yourself.",
            "tools": ["Read", "Grep", "Glob", "Bash"]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_subagent_has_a_description_and_prompt() {
        let agents = definitions();
        for (name, agent) in agents.as_object().unwrap() {
            assert!(agent["description"].is_string(), "{name}");
            assert!(agent["prompt"].is_string(), "{name}");
        }
    }
}
