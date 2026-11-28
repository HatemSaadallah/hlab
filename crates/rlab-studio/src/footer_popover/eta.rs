//! The ETA popover: what the footer's ETA assumes, and each unfinished substep's time
//! left with where that number came from.

use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::eta::{Basis, Eta, SubstepEta};
use rlab_app::time::{local_when, span_label};

use crate::Studio;

/// Substeps listed before "and N more".
const LISTED: usize = 12;

impl Studio {
    pub(super) fn eta_popover(&self, muted: Hsla, _cx: &mut Context<Self>) -> Div {
        let state = &self.workspace.eta;
        let body = div().v_flex().gap_2().w(px(460.)).text_sm();
        if let Some(error) = &state.error {
            return body.child(format!("The ETA could not be worked out: {error}"));
        }
        let Some(eta) = &state.eta else {
            return body.child("Every substep of the workflow is done.");
        };
        let finish = local_when(eta.finish_unix, rlab_app::agents::live::unix_now())
            .unwrap_or_else(|| "an unreadable time".to_string());
        let mut body = body
            .child(div().font_semibold().child(format!(
                "About {} left, done around {finish}",
                span_label(eta.minutes_left)
            )))
            .children(
                self.eta_assumptions(eta)
                    .into_iter()
                    .map(|line| div().text_xs().text_color(muted).child(line)),
            );
        let mut rows: Vec<&SubstepEta> = eta.substeps.iter().collect();
        // Work in progress first: that is where the near-term time goes.
        rows.sort_by_key(|row| row.basis.is_none() as u8 + (row.basis != Some(Basis::Agent)) as u8);
        for row in rows.iter().take(LISTED) {
            body = body.child(eta_row(row, eta.plan_scale, muted));
        }
        if rows.len() > LISTED {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("and {} more", rows.len() - LISTED)),
            );
        }
        body
    }

    /// What the number takes for granted, one line each.
    fn eta_assumptions(&self, eta: &Eta) -> Vec<String> {
        let mut lines = Vec::new();
        match self.status_bar.agents.as_ref().map(|agents| agents.max_sessions) {
            Some(0) => lines.push(
                "The session limit is 0, so no substep starts until it is raised; the ETA assumes one at a time."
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
        if (eta.plan_scale - 1.0).abs() >= 0.1 {
            lines.push(format!(
                "Finished substeps took {:.1}× their planned time, so plan estimates are scaled to match.",
                eta.plan_scale
            ));
        }
        lines
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

fn eta_row(row: &SubstepEta, scale: f64, muted: Hsla) -> Div {
    let time = row
        .minutes_left
        .map_or("no estimate yet".to_string(), span_label);
    let source = match row.basis {
        Some(Basis::Agent) if row.note.is_empty() => "its agent's estimate".to_string(),
        Some(Basis::Agent) => format!("agent: {}", row.note),
        Some(Basis::Plan) if (scale - 1.0).abs() >= 0.1 => format!("plan ×{scale:.1}"),
        Some(Basis::Plan) => "plan".to_string(),
        Some(Basis::History) => "like a typical finished substep".to_string(),
        Some(Basis::Checking) => "being checked".to_string(),
        None => String::new(),
    };
    let source = if row.overdue {
        format!("past its estimate · {source}")
    } else {
        source
    };
    div()
        .h_flex()
        .gap_2()
        .items_start()
        .child(div().flex_1().min_w_0().child(row.title.clone()))
        .child(div().flex_shrink_0().child(time))
        .child(
            div()
                .w(px(170.))
                .flex_shrink_0()
                .text_xs()
                .text_color(muted)
                .child(source),
        )
}
