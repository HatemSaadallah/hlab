//! The contract appended to the agent's system prompt for one card.

use crate::project::card::Card;
use crate::project::playbook::Playbook;
use crate::types::StepKind;

const TEMPLATE: &str = include_str!("../../../../assets/prompts/agent.md");
const PLANNING_TEMPLATE: &str = include_str!("../../../../assets/prompts/planning.md");
const LEAD_TEMPLATE: &str = include_str!("../../../../assets/prompts/lead.md");
const REVISION_TEMPLATE: &str = include_str!("../../../../assets/prompts/revision.md");

/// The project lead's system prompt.
pub fn render_lead() -> String {
    LEAD_TEMPLATE.to_string()
}

pub fn render_planning(card: &Card) -> String {
    PLANNING_TEMPLATE.replace("{request}", &card.body)
}

/// The prompt of a planner drafting a change to the approved workflow; `workflow` says
/// where every substep stands (`plan::revision::context`).
pub fn render_revision(card: &Card, workflow: &str) -> String {
    REVISION_TEMPLATE
        .replace("{request}", card.body.trim())
        .replace("{workflow}", workflow.trim())
}

pub fn render(card: &Card, playbook: &Playbook) -> String {
    TEMPLATE
        .replace("{card_id}", &card.meta.id)
        .replace("{card_title}", &card.meta.title)
        .replace("{playbook_title}", &playbook.title)
        .replace("{playbook_summary}", &playbook.summary)
        .replace("{steps}", &steps(card, playbook))
        .replace("{current_step}", &card.meta.step)
}

fn steps(card: &Card, playbook: &Playbook) -> String {
    let mut lines = Vec::new();
    for (index, step) in playbook.steps.iter().enumerate() {
        let tag = match step.kind {
            StepKind::Ask => " [ASK]",
            StepKind::Gate => " [GATE]",
            StepKind::Run => " [RUN]",
            StepKind::Check => " [CHECKER]",
            StepKind::Work => "",
        };
        lines.push(format!(
            "{}. `{}` {}{tag}: {}",
            index + 1,
            step.id,
            step.title,
            step.summary
        ));
        for template in &step.produces {
            lines.push(format!(
                "   - produces {}",
                template.replace("{id}", &card.meta.id)
            ));
        }
        for question in &step.ask {
            lines.push(format!("   - ask: {question}"));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_names_the_card_its_step_and_every_playbook_step() {
        let text = "---\nid: e0009-x\nkind: experiment\ntitle: X\nplaybook: experiment\nstep: config\nstatus: implement\n---\n";
        let card = Card::parse(text).unwrap();
        let playbook = Playbook::bundled("experiment").unwrap();
        let prompt = render(&card, &playbook);
        assert!(prompt.contains("card `e0009-x`"));
        assert!(prompt.contains("The card is on step `config`."));
        assert!(prompt.contains("research/experiments/e0009-x/hypothesis.md"));
        assert!(!prompt.contains('{'), "unfilled placeholder in prompt");
        for step in &playbook.steps {
            assert!(prompt.contains(&format!("`{}`", step.id)));
        }
    }

    #[test]
    fn planning_prompt_contains_the_request_and_waits_for_approval() {
        let text = "---\nid: f0001-plan\nkind: feature\ntitle: Plan\nplaybook: draft-f0001-plan\nstep: planning\nstatus: plan\n---\nCompare two optimizers";
        let card = Card::parse(text).unwrap();
        let prompt = render_planning(&card);

        assert!(prompt.contains("Compare two optimizers"));
        assert!(prompt.contains("mcp__hlab__propose_flow"));
        assert!(prompt.contains("Wait for the researcher"));
        assert!(prompt.contains("to approve the flow"));
        assert!(!prompt.contains("Begin work on this card"));
    }

    #[test]
    fn revision_prompt_carries_the_request_and_the_workflow_and_names_its_tool() {
        let text = "---\nid: f0009-change\nkind: feature\ntitle: Change\nplaybook: draft-f0009-change\nstep: planning\nstatus: plan\nparent: workflow-f0001\n---\nRewrite finished code as notebooks";
        let card = Card::parse(text).unwrap();
        let prompt = render_revision(&card, "- `data` Prepare data — done");
        assert!(prompt.contains("Rewrite finished code as notebooks"));
        assert!(prompt.contains("- `data` Prepare data — done"));
        assert!(prompt.contains("mcp__hlab__submit_revision"));
        assert!(!prompt.contains("{request}") && !prompt.contains("{workflow}"));
    }
}
