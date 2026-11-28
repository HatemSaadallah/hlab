//! The ETA chip in the footer: how long the approved workflow has left and when it should
//! be done. The number is computed on the tick (see `rlab_app::workspace::EtaState`).

use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::time::{local_when, span_label};

use super::FooterMenu;
use crate::Studio;

impl Studio {
    pub(super) fn eta_chip(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        self.workspace.workflow.as_ref()?;
        let state = &self.workspace.eta;
        let theme = cx.theme();
        let (value, detail, color) = match (&state.eta, &state.error) {
            (_, Some(_)) => ("unavailable".to_string(), None, theme.danger),
            (None, None) => ("all substeps done".to_string(), None, theme.success),
            (Some(eta), None) => {
                // Substeps with no estimate are left out, so the real time is at least this.
                let at_least = if eta.unknown > 0 { "≥ " } else { "" };
                let value = format!("{at_least}{}", span_label(eta.minutes_left));
                let finish = local_when(eta.finish_unix, rlab_app::agents::live::unix_now())
                    .map(|when| format!("done ~{when}"));
                let attention = eta.waiting_on_you > 0 || eta.substeps.iter().any(|s| s.overdue);
                let color = if attention {
                    theme.warning
                } else {
                    theme.primary
                };
                (value, finish, color)
            }
        };
        let menu = FooterMenu::Eta;
        Some(self.footer_button("footer-eta", menu, "ETA", value, detail, color, cx))
    }
}
