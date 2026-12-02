//! Temp projects for the board's tests: real hlab-core files, no agents.

use std::path::Path;

use hlab_core::project::layout;
use hlab_core::project::plan::{self, Proposal, WorkflowManifest};
use hlab_core::project::scaffold;
use serde_json::json;

/// An approved workflow: "Set up" holds `data` and `env`; "Train" holds `train`, which
/// waits on both.
pub fn workflow(root: &Path) -> WorkflowManifest {
    if !layout::is_project(root) {
        scaffold::init(root, None).unwrap();
    }
    let proposal: Proposal = serde_json::from_value(json!({
        "title": "Compare learning rates",
        "kind": "experiment",
        "summary": "Train the same network at three learning rates.",
        "phases": [
            { "id": "setup", "title": "Set up", "substeps": [
                { "id": "data", "title": "Prepare the data", "kind": "work", "depends_on": [],
                  "summary": "Download and split the dataset." },
                { "id": "env", "title": "Pin the environment", "kind": "work", "depends_on": [] }
            ]},
            { "id": "train", "title": "Train", "substeps": [
                { "id": "train", "title": "Train three models", "kind": "work",
                  "depends_on": ["data", "env"] }
            ]}
        ]
    }))
    .unwrap();
    let planner = plan::start_planning(root, "Compare learning rates").unwrap();
    let revision = plan::save_draft(root, &planner.meta.id, &proposal).unwrap();
    plan::approve(root, &planner.meta.id, &revision).unwrap()
}
