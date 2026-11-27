//! The banner offering to resume work that was cut off when rlab last closed.

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;

use crate::Studio;

/// Whether the banner lists each interrupted agent with its own Resume button.
#[derive(Default)]
pub struct ResumeBanner {
    expanded: bool,
}

impl Studio {
    pub fn resume_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let pending = self.workspace.interrupted.pending.clone();
        if pending.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let names: Vec<String> = pending.iter().map(|card| self.agent_title(card)).collect();
        let headline = if pending.len() == 1 {
            format!("“{}” was working when rlab closed.", names[0])
        } else {
            format!("{} agents were working when rlab closed.", pending.len())
        };
        let all = pending.clone();
        let mut banner = div()
            .v_flex()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.warning.opacity(0.45))
            .bg(theme.warning.opacity(0.10))
            .child(
                div()
                    .h_flex()
                    .gap_3()
                    .items_center()
                    .child(div().size(px(9.)).rounded_full().bg(theme.warning))
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_semibold().child(headline))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .truncate()
                                    .child(names.join(" · ")),
                            ),
                    )
                    .child(
                        Button::new("resume-choose")
                            .ghost()
                            .label(if self.resume.expanded {
                                "Hide"
                            } else {
                                "Choose…"
                            })
                            .on_click(cx.listener(|studio, _, _, cx| {
                                studio.resume.expanded = !studio.resume.expanded;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("resume-dismiss")
                            .ghost()
                            .label("Dismiss")
                            .on_click(cx.listener(|studio, _, _, cx| {
                                studio.workspace.dismiss_interrupted();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("resume-all")
                            .primary()
                            .label("Resume all")
                            .on_click(cx.listener(move |studio, _, _, cx| {
                                studio.workspace.resume_interrupted(&all);
                                cx.notify();
                            })),
                    ),
            );
        if self.resume.expanded {
            for (card, name) in pending.into_iter().zip(names) {
                banner = banner.child(
                    div()
                        .h_flex()
                        .gap_3()
                        .items_center()
                        .pl_6()
                        .child(div().flex_1().text_sm().child(name))
                        .child(
                            Button::new(SharedString::from(format!("resume-{card}")))
                                .small()
                                .label("Resume")
                                .on_click(cx.listener(move |studio, _, _, cx| {
                                    studio
                                        .workspace
                                        .resume_interrupted(std::slice::from_ref(&card));
                                    cx.notify();
                                })),
                        ),
                );
            }
        }
        Some(banner)
    }

    /// A readable name for the agent working on `card`.
    pub fn agent_title(&self, card: &str) -> String {
        if card == rlab_app::agents::LEAD_ID {
            return "The lead".to_string();
        }
        self.workspace
            .project
            .as_ref()
            .and_then(|project| project.card(card))
            .map_or(card.to_string(), |c| c.meta.title.clone())
    }
}
