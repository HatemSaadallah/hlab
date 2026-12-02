//! Prompt-first workflows. The researcher writes a prompt; a planner proposes a workflow
//! of major steps and substeps (`proposal`); the researcher approves the exact revision
//! they reviewed (`approve`); each substep then runs as its own task with its own
//! independent check (`generate`). Drafts and the approved manifest live in `store`.

pub mod approve;
pub mod generate;
pub mod planning;
pub mod proposal;
pub mod report;
pub mod revision;
pub mod store;
pub(crate) mod transaction;

pub use approve::approve;
pub use planning::{
    abandon_workflow, active_planner, discard_planner, is_planner, propose, start_planning,
};
pub use proposal::{MajorStep, Proposal, Substep};
pub use store::{
    ChangeRecord, Draft, RetiredSubstep, WorkflowManifest, current_revision, load_draft,
    load_manifest, save_draft,
};
