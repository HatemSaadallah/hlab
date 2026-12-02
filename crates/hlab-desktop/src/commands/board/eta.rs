//! Each substep's own ETA, for the board, the graph and the substep header: how much
//! work it has left and when it should be done, waiting for its prerequisites and a free
//! agent slot included. The footer shows the whole workflow's.

use std::collections::HashMap;

use hlab_app::eta::Eta;
use hlab_app::workspace::Workspace;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StepEta {
    /// Minutes of its own work left; `None` when nothing is known about it yet.
    pub minutes_left: Option<f64>,
    /// When it should be done, Unix seconds; `None` when that cannot be worked out.
    pub finish_unix: Option<f64>,
    /// It has run past its estimate.
    pub overdue: bool,
    /// Where the estimate comes from, e.g. "its agent's estimate".
    pub source: String,
}

/// The ETA of every unfinished substep, by substep id.
pub fn step_etas(workspace: &Workspace) -> HashMap<String, StepEta> {
    workspace
        .eta
        .eta
        .as_ref()
        .map_or_else(HashMap::new, from_eta)
}

fn from_eta(eta: &Eta) -> HashMap<String, StepEta> {
    eta.substeps
        .iter()
        .map(|row| {
            let step = StepEta {
                minutes_left: row.minutes_left,
                finish_unix: row.finish_unix.map(|unix| unix as f64),
                overdue: row.overdue,
                source: crate::commands::status::eta::source_label(row, eta.plan_scale),
            };
            (row.substep.clone(), step)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use hlab_app::eta::{Basis, SubstepEta};
    use hlab_app::graph::SubstepStatus;

    use super::*;

    #[test]
    fn each_unfinished_substep_gets_its_time_left_and_finish() {
        let eta = Eta {
            minutes_left: 40.0,
            finish_unix: 1_000_000 + 2400,
            substeps: vec![SubstepEta {
                substep: "smoke".into(),
                title: "Smoke run".into(),
                status: SubstepStatus::Working,
                minutes_left: Some(25.0),
                basis: Some(Basis::Agent),
                note: String::new(),
                overdue: false,
                finish_unix: Some(1_000_000 + 1500),
            }],
            unknown: 0,
            waiting_on_you: 0,
            plan_scale: 1.0,
        };
        let steps = from_eta(&eta);
        let smoke = &steps["smoke"];
        assert_eq!(smoke.minutes_left, Some(25.0));
        assert_eq!(smoke.finish_unix, Some(1_001_500.0));
        assert_eq!(smoke.source, "its agent's estimate");
        assert!(!steps.contains_key("done-one"));
    }
}
