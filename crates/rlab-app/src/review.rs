//! Notes the researcher writes on steps of a proposed workflow, and the message the
//! planner receives for them.

use std::collections::BTreeSet;

use rlab_core::project::plan::Proposal;

/// A step the researcher selected to comment on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StepRef {
    Major(String),
    Substep(String),
}

fn title<'a>(proposal: &'a Proposal, step: &'a StepRef) -> &'a str {
    match step {
        StepRef::Major(id) => proposal
            .major_steps
            .iter()
            .find(|major| &major.id == id)
            .map_or(id.as_str(), |major| major.title.as_str()),
        StepRef::Substep(id) => proposal
            .substep(id)
            .map_or(id.as_str(), |step| step.title.as_str()),
    }
}

/// How a selected step is shown to the researcher.
pub fn label(proposal: &Proposal, step: &StepRef) -> String {
    match step {
        StepRef::Major(_) => format!("{} (whole step)", title(proposal, step)),
        StepRef::Substep(_) => title(proposal, step).to_string(),
    }
}

/// How a selected step is named for the planner: its id, so there is no doubt.
pub fn describe(proposal: &Proposal, step: &StepRef) -> String {
    match step {
        StepRef::Major(id) => format!("major step `{id}` ({})", title(proposal, step)),
        StepRef::Substep(id) => format!("substep `{id}` ({})", title(proposal, step)),
    }
}

/// The message the planner receives for a note.
pub fn note_message(proposal: &Proposal, selected: &BTreeSet<StepRef>, note: &str) -> String {
    format!(
        "A suggestion from the researcher about these steps of the proposed workflow:\n{}\n\n{}\n\nRevise the workflow with propose_flow if you agree, or explain why not.",
        step_lines(proposal, selected),
        note.trim()
    )
}

/// The message a revision planner receives for a note on its proposed change, where
/// `proposal` is the workflow as the change leaves it.
pub fn revision_note_message(
    proposal: &Proposal,
    selected: &BTreeSet<StepRef>,
    note: &str,
) -> String {
    format!(
        "A suggestion from the researcher about these steps of your proposed change to the workflow:\n{}\n\n{}\n\nRevise the change with submit_revision if you agree, or explain why not.",
        step_lines(proposal, selected),
        note.trim()
    )
}

fn step_lines(proposal: &Proposal, selected: &BTreeSet<StepRef>) -> String {
    let steps: Vec<String> = selected
        .iter()
        .map(|step| format!("- {}", describe(proposal, step)))
        .collect();
    steps.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rlab_core::project::plan::{MajorStep, Substep};
    use rlab_core::types::{Kind, StepKind};

    fn proposal() -> Proposal {
        let substep = Substep {
            id: "data".to_string(),
            title: "Prepare CIFAR-10".to_string(),
            kind: StepKind::Work,
            summary: String::new(),
            depends_on: Vec::new(),
            produces: Vec::new(),
            tools: Vec::new(),
            ask: Vec::new(),
            gate: None,
            subagent: None,
            estimate_minutes: None,
        };
        Proposal {
            title: "LPL".to_string(),
            kind: Kind::Reproduce,
            summary: String::new(),
            major_steps: vec![MajorStep {
                id: "setup".to_string(),
                title: "Setup".to_string(),
                summary: String::new(),
                substeps: vec![substep],
            }],
        }
    }

    #[test]
    fn a_shared_note_names_every_selected_step() {
        let selected = BTreeSet::from([
            StepRef::Major("setup".to_string()),
            StepRef::Substep("data".to_string()),
        ]);
        let message = note_message(&proposal(), &selected, "Use the HPC for these.");
        assert!(message.contains("- major step `setup` (Setup)"));
        assert!(message.contains("- substep `data` (Prepare CIFAR-10)"));
        assert!(message.contains("Use the HPC for these."));
    }
}
