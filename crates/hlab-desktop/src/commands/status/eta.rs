//! The ETA popover: what the footer's ETA takes for granted, and each unfinished
//! substep's time left with where that number came from.

use hlab_app::eta::{Basis, Eta, SubstepEta};
use serde::Serialize;

use super::choices::SubstepStanding;
use super::footer::EtaState;

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EtaRow {
    pub substep: String,
    pub title: String,
    pub standing: SubstepStanding,
    /// `None` when nothing is known about it yet.
    pub minutes_left: Option<f64>,
    /// Where the number came from: "its agent's estimate", "plan ×1.4", …
    pub source: String,
    /// It has run past its estimate.
    pub overdue: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EtaDetails {
    pub state: EtaState,
    /// Why it could not be worked out, when unavailable.
    pub error: Option<String>,
    pub minutes_left: f64,
    pub finish_unix: f64,
    /// What the number assumes, one sentence each.
    pub assumptions: Vec<String>,
    /// Work in progress first, then planned, then substeps with no estimate.
    pub rows: Vec<EtaRow>,
}

/// The details for the popover. `max_sessions` is `None` when the settings could not be
/// read; then no line about the session limit is shown.
pub fn eta_details(
    eta: Option<&Eta>,
    error: Option<&str>,
    max_sessions: Option<usize>,
) -> EtaDetails {
    let mut details = EtaDetails {
        state: EtaState::Done,
        error: None,
        minutes_left: 0.0,
        finish_unix: 0.0,
        assumptions: Vec::new(),
        rows: Vec::new(),
    };
    if let Some(error) = error {
        details.state = EtaState::Unavailable;
        details.error = Some(error.to_string());
        return details;
    }
    let Some(eta) = eta else {
        return details;
    };
    let mut rows: Vec<&SubstepEta> = eta.substeps.iter().collect();
    rows.sort_by_key(|row| row_order(row));
    EtaDetails {
        state: EtaState::Running,
        minutes_left: eta.minutes_left,
        finish_unix: eta.finish_unix as f64,
        assumptions: assumptions(eta, max_sessions),
        rows: rows
            .into_iter()
            .map(|row| eta_row(row, eta.plan_scale))
            .collect(),
        ..details
    }
}

/// Work in progress first: that is where the near-term time goes. The sort is stable,
/// so substeps keep their workflow order within each group.
fn row_order(row: &SubstepEta) -> u8 {
    match row.basis {
        Some(Basis::Agent | Basis::Checking) => 0,
        Some(Basis::Plan | Basis::History) => 1,
        None => 2,
    }
}

fn scaled(scale: f64) -> bool {
    (scale - 1.0).abs() >= 0.1
}

/// What the number takes for granted, one line each.
pub fn assumptions(eta: &Eta, max_sessions: Option<usize>) -> Vec<String> {
    let mut lines = Vec::new();
    match max_sessions {
        Some(0) => lines.push(
            "The session limit is 0, so no substep starts until it is raised; the ETA \
             assumes one at a time."
                .to_string(),
        ),
        Some(1) => lines.push(
            "Runs the remaining substeps one at a time, in order of their prerequisites."
                .to_string(),
        ),
        Some(slots) => lines.push(format!(
            "Runs the remaining substeps in order of their prerequisites, up to {slots} at once."
        )),
        None => {}
    }
    if eta.waiting_on_you > 0 {
        lines.push(format!(
            "{} waiting on you: it assumes you answer now.",
            plural(eta.waiting_on_you, "substep is", "substeps are")
        ));
    }
    if eta.unknown > 0 {
        lines.push(format!(
            "{} no estimate yet and {} left out, so it can only take longer.",
            plural(eta.unknown, "substep has", "substeps have"),
            if eta.unknown == 1 { "is" } else { "are" }
        ));
    }
    if scaled(eta.plan_scale) {
        lines.push(format!(
            "Finished substeps took {:.1}× their planned time, so plan estimates are scaled \
             to match.",
            eta.plan_scale
        ));
    }
    lines
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

fn eta_row(row: &SubstepEta, scale: f64) -> EtaRow {
    EtaRow {
        substep: row.substep.clone(),
        title: row.title.clone(),
        standing: row.status.into(),
        minutes_left: row.minutes_left,
        source: source_label(row, scale),
        overdue: row.overdue,
    }
}

/// Where a substep's remaining time comes from, in words.
pub fn source_label(row: &SubstepEta, scale: f64) -> String {
    match row.basis {
        Some(Basis::Agent) if row.note.trim().is_empty() => "its agent's estimate".to_string(),
        Some(Basis::Agent) => format!("agent: {}", row.note.trim()),
        Some(Basis::Plan) if scaled(scale) => format!("plan ×{scale:.1}"),
        Some(Basis::Plan) => "the plan's estimate".to_string(),
        Some(Basis::History) => "like a typical finished substep".to_string(),
        Some(Basis::Checking) => "being checked".to_string(),
        None => "no estimate yet".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use hlab_app::graph::SubstepStatus;

    use super::*;

    fn row(substep: &str, basis: Option<Basis>, note: &str) -> SubstepEta {
        SubstepEta {
            substep: substep.into(),
            title: format!("Substep {substep}"),
            status: SubstepStatus::Ready,
            minutes_left: basis.map(|_| 20.0),
            basis,
            note: note.into(),
            overdue: false,
            finish_unix: None,
        }
    }

    fn eta(substeps: Vec<SubstepEta>) -> Eta {
        Eta {
            minutes_left: 90.0,
            finish_unix: 1_795_798_800,
            substeps,
            unknown: 0,
            waiting_on_you: 0,
            plan_scale: 1.0,
        }
    }

    #[test]
    fn work_in_progress_comes_first_and_unknowns_last() {
        let eta = eta(vec![
            row("a", None, ""),
            row("b", Some(Basis::Plan), ""),
            row("c", Some(Basis::Agent), ""),
            row("d", Some(Basis::Checking), ""),
            row("e", Some(Basis::History), ""),
        ]);
        let details = eta_details(Some(&eta), None, Some(2));
        let order: Vec<&str> = details
            .rows
            .iter()
            .map(|row| row.substep.as_str())
            .collect();
        assert_eq!(order, ["c", "d", "b", "e", "a"]);
    }

    #[test]
    fn each_row_says_where_its_number_came_from() {
        let mut eta = eta(vec![
            row("a", Some(Basis::Agent), "  waiting on the GPU "),
            row("b", Some(Basis::Plan), ""),
            row("c", None, ""),
        ]);
        eta.plan_scale = 1.4;
        let details = eta_details(Some(&eta), None, Some(2));
        let sources: Vec<&str> = details.rows.iter().map(|row| row.source.as_str()).collect();
        assert_eq!(
            sources,
            ["agent: waiting on the GPU", "plan ×1.4", "no estimate yet"]
        );
    }

    #[test]
    fn assumptions_name_the_limit_the_wait_the_unknowns_and_the_scale() {
        let mut eta = eta(Vec::new());
        eta.waiting_on_you = 1;
        eta.unknown = 2;
        eta.plan_scale = 0.6;
        let lines = assumptions(&eta, Some(3));
        assert_eq!(lines.len(), 4);
        assert!(lines[0].contains("up to 3 at once"));
        assert_eq!(
            lines[1],
            "1 substep is waiting on you: it assumes you answer now."
        );
        assert!(lines[2].starts_with("2 substeps have no estimate yet and are left out"));
        assert!(lines[3].contains("0.6×"));
    }

    #[test]
    fn a_session_limit_of_zero_is_called_out() {
        let lines = assumptions(&eta(Vec::new()), Some(0));
        assert!(lines[0].starts_with("The session limit is 0"));
        assert!(assumptions(&eta(Vec::new()), None).is_empty());
    }

    #[test]
    fn an_error_or_nothing_left_has_no_rows() {
        let broken = eta_details(None, Some("Cannot read the substeps' traces"), Some(2));
        assert_eq!(broken.state, EtaState::Unavailable);
        assert!(broken.error.unwrap().contains("traces"));
        let done = eta_details(None, None, Some(2));
        assert_eq!(done.state, EtaState::Done);
        assert!(done.rows.is_empty());
    }
}
