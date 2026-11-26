//! GPU-hour budgets. The researcher sets a card's budget (`rlab budget set`, which the
//! agent can only run with the researcher's approval). Runs refuse to start once it is
//! used up, and `rlab run` warns at half and at nine tenths so the agent asks early.

use std::path::Path;

use super::record;
use crate::error::{Error, Result};
use crate::project::Project;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    pub used_hours: f64,
    pub budget_hours: Option<f64>,
}

impl Usage {
    pub fn fraction(&self) -> Option<f64> {
        self.budget_hours
            .map(|budget| self.used_hours / budget.max(1e-9))
    }

    /// A line for the agent at 50% and 90% of the budget.
    pub fn warning(&self) -> Option<String> {
        let fraction = self.fraction()?;
        let level = if fraction >= 0.9 {
            "90%"
        } else if fraction >= 0.5 {
            "50%"
        } else {
            return None;
        };
        Some(format!(
            "Budget: {:.2} of {:.2} GPU-hours used (over {level}). Ask the researcher with ask_user whether to continue before starting more runs.",
            self.used_hours,
            self.budget_hours.unwrap_or_default()
        ))
    }
}

pub fn usage(root: &Path, card_id: &str) -> Result<Usage> {
    let project = Project::load(root)?;
    let budget_hours = project
        .card(card_id)
        .and_then(|card| card.meta.budget_hours);
    let used_hours: f64 = record::list(root, card_id)?
        .iter()
        .map(|run| record::hours_used(root, run))
        .sum();
    // An empty f64 sum is -0.0, which would print as "-0.00".
    let used_hours = used_hours + 0.0;
    Ok(Usage {
        used_hours,
        budget_hours,
    })
}

/// Refuse to start a run once the budget is used up.
pub fn check(root: &Path, card_id: &str) -> Result<()> {
    let usage = usage(root, card_id)?;
    if usage
        .budget_hours
        .is_some_and(|budget| usage.used_hours >= budget)
    {
        return Err(Error::Config(format!(
            "the budget of {:.2} GPU-hours for {card_id} is used up ({:.2} used). Ask the researcher; only they can extend it with `rlab budget set`.",
            usage.budget_hours.unwrap_or_default(),
            usage.used_hours
        )));
    }
    Ok(())
}

/// Set the card's budget. Agents may only run this with the researcher's approval.
pub fn set(root: &Path, card_id: &str, hours: f64) -> Result<()> {
    let project = Project::load(root)?;
    let mut card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?
        .clone();
    card.meta.budget_hours = Some(hours);
    let path = project
        .research_dir()
        .join("cards")
        .join(format!("{card_id}.md"));
    std::fs::write(&path, card.render()?).map_err(|source| Error::Io { path, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_start_at_half_the_budget() {
        let half = Usage {
            used_hours: 1.0,
            budget_hours: Some(2.0),
        };
        assert!(half.warning().unwrap().contains("50%"));
        let little = Usage {
            used_hours: 0.1,
            budget_hours: Some(2.0),
        };
        assert!(little.warning().is_none());
        let unlimited = Usage {
            used_hours: 99.0,
            budget_hours: None,
        };
        assert!(unlimited.warning().is_none());
    }

    #[test]
    fn spent_budget_refuses_new_runs() {
        let dir = tempfile::tempdir().unwrap();
        let card = "---\nid: e1\nkind: experiment\ntitle: t\nplaybook: experiment\nstep: run\nstatus: implement\nbudget_hours: 0.0\n---\n";
        std::fs::create_dir_all(dir.path().join("research/cards")).unwrap();
        std::fs::write(dir.path().join("research/cards/e1.md"), card).unwrap();
        assert!(check(dir.path(), "e1").is_err());
        set(dir.path(), "e1", 3.0).unwrap();
        assert!(check(dir.path(), "e1").is_ok());
    }
}
