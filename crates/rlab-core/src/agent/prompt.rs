//! The contract appended to the agent's system prompt for one card.

use crate::project::card::Card;
use crate::project::playbook::{Playbook, StepKind};

const TEMPLATE: &str = include_str!("../../../../assets/prompts/agent.md");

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
}
