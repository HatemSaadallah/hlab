//! Reviewing the planner's proposed workflow: approve or discard it from a bar pinned at
//! the top, and select one or more steps to send the planner a shared sticky note.

use std::collections::BTreeSet;

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rlab_app::agents::AgentCommand;
use rlab_app::review::{StepRef, label, note_message};
use rlab_core::project::plan::{Draft, MajorStep, Proposal, Substep};

use crate::Studio;

/// Selected steps and the note being written about them.
pub struct PlanReview {
    pub selected: BTreeSet<StepRef>,
    pub note: Entity<TextareaState>,
}

impl PlanReview {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        PlanReview {
            selected: BTreeSet::new(),
            note: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder("Your suggestion for the selected steps")
                    .rows(4)
            }),
        }
    }
}

impl Studio {
    /// The plan review pane for planner `planner_id`.
    pub fn plan_review(&self, planner_id: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let pane = div()
            .id("plan-review")
            .v_flex()
            .min_w_0()
            .min_h_0()
            .flex_1();
        let Some(draft) = &self.workspace.plan_draft else {
            return pane.p_5().gap_2().child(div().text_xl().child("Planning")).child(
                div().text_sm().text_color(cx.theme().muted_foreground).child(
                    "The planner is reading your request and the project. Its proposed workflow appears here for you to review.",
                ),
            );
        };
        let mut list = div()
            .id("plan-steps")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .v_flex()
            .gap_3()
            .p_5();
        if !draft.proposal.summary.is_empty() {
            list = list.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(draft.proposal.summary.clone()),
            );
        }
        let selected = self.review.selected.clone();
        let toggle: crate::graph::OnNodeClick = std::rc::Rc::new(|studio, substep, _, _| {
            let step = StepRef::Substep(substep.to_string());
            if !studio.review.selected.remove(&step) {
                studio.review.selected.insert(step);
            }
        });
        list = list.child(self.workflow_graph(
            "plan-graph",
            &draft.proposal,
            |substep| crate::graph::NodeLook {
                status: None,
                selected: selected.contains(&StepRef::Substep(substep.to_string())),
            },
            toggle,
            cx,
        ));
        for major in &draft.proposal.major_steps {
            list = list.child(self.major_step(&draft.proposal, major, cx));
        }
        // The note floats over the bottom of the list, so selecting a step never moves
        // the steps under the pointer; extra padding keeps the last steps reachable.
        let mut body = div().relative().flex_1().min_h_0().v_flex();
        if self.review.selected.is_empty() {
            body = body.child(list);
        } else {
            body = body.child(list.pb(px(300.))).child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .child(self.sticky_note(planner_id, &draft.proposal, cx)),
            );
        }
        pane.child(self.review_bar(planner_id, draft, cx))
            .child(body)
    }

    fn review_bar(&self, planner_id: &str, draft: &Draft, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let substeps = draft.proposal.substeps().count();
        let counts = format!(
            "{} major steps · {substeps} substeps · click steps to leave a note",
            draft.proposal.major_steps.len()
        );
        let approve_id = planner_id.to_string();
        let discard_id = planner_id.to_string();
        let revision = draft.revision.clone();
        let discard = Button::new("discard-plan")
            .ghost()
            .label("Discard plan")
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.workspace.discard_plan(&discard_id);
                studio.review.selected.clear();
                cx.notify();
            }));
        let approve = Button::new("approve-workflow")
            .primary()
            .label("Approve workflow & start")
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.workspace.approve_plan(&approve_id, &revision);
                studio.review.selected.clear();
                cx.notify();
            }));
        div()
            .v_flex()
            .gap_2()
            .flex_shrink_0()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .child(
                div()
                    .text_lg()
                    .font_semibold()
                    .child(draft.proposal.title.clone()),
            )
            .child(
                div()
                    .h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(counts),
                    )
                    .child(discard)
                    .child(approve),
            )
    }

    fn major_step(&self, proposal: &Proposal, major: &MajorStep, cx: &mut Context<Self>) -> Div {
        let header = self.selectable(
            StepRef::Major(major.id.clone()),
            div()
                .v_flex()
                .gap_1()
                .child(div().text_lg().font_semibold().child(major.title.clone()))
                .when(!major.summary.is_empty(), |this| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(major.summary.clone()),
                    )
                }),
            cx,
        );
        let mut group = div().v_flex().gap_2().child(header);
        for substep in &major.substeps {
            group = group.child(self.substep(proposal, substep, cx));
        }
        group
    }

    fn substep(
        &self,
        proposal: &Proposal,
        step: &Substep,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let muted = cx.theme().muted_foreground;
        let after = if step.depends_on.is_empty() {
            "Starts right away, alongside other ready substeps".to_string()
        } else {
            let names: Vec<&str> = step
                .depends_on
                .iter()
                .map(|id| {
                    proposal
                        .substep(id)
                        .map_or(id.as_str(), |dep| dep.title.as_str())
                })
                .collect();
            format!("After {}", names.join(", "))
        };
        let mut body = div()
            .v_flex()
            .gap_1()
            .child(div().font_semibold().child(step.title.clone()));
        if !step.summary.is_empty() {
            body = body.child(div().text_sm().child(step.summary.clone()));
        }
        body = body.child(div().text_xs().text_color(muted).child(after));
        if !step.produces.is_empty() {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("Produces {}", step.produces.join(", "))),
            );
        }
        if let Some(gate) = step.gate {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("Gate {gate}: {}", gate.title())),
            );
        }
        self.selectable(StepRef::Substep(step.id.clone()), body, cx)
            .ml_4()
    }

    /// A step that toggles its selection when clicked.
    fn selectable(&self, step: StepRef, content: Div, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let selected = self.review.selected.contains(&step);
        let id = match &step {
            StepRef::Major(id) => format!("major-{id}"),
            StepRef::Substep(id) => format!("substep-{id}"),
        };
        div()
            .id(SharedString::from(id))
            .h_flex()
            .gap_3()
            .items_start()
            .p_3()
            .rounded_lg()
            .border_1()
            .cursor_pointer()
            .border_color(if selected {
                theme.warning
            } else {
                theme.border
            })
            .bg(if selected {
                theme.warning.opacity(0.10)
            } else {
                theme.muted.opacity(0.4)
            })
            .hover(|style| style.border_color(theme.warning.opacity(0.6)))
            .child(
                div()
                    .size(px(16.))
                    .flex_shrink_0()
                    .rounded_sm()
                    .border_1()
                    .border_color(if selected {
                        theme.warning
                    } else {
                        theme.border
                    })
                    .text_xs()
                    .text_center()
                    .when(selected, |this| this.child("✓")),
            )
            .child(div().flex_1().min_w_0().child(content))
            .on_click(cx.listener(move |studio, _, _, cx| {
                if !studio.review.selected.remove(&step) {
                    studio.review.selected.insert(step.clone());
                }
                cx.notify();
            }))
    }

    fn sticky_note(&self, planner_id: &str, proposal: &Proposal, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let mut chips = div().h_flex().flex_wrap().gap_1();
        for step in &self.review.selected {
            let label = label(proposal, step);
            let remove = step.clone();
            chips = chips.child(
                Button::new(SharedString::from(format!("chip-{label}")))
                    .xsmall()
                    .ghost()
                    .label(format!("{label}  ×"))
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.review.selected.remove(&remove);
                        cx.notify();
                    })),
            );
        }
        let planner = planner_id.to_string();
        let proposal = proposal.clone();
        let count = self.review.selected.len();
        div()
            .v_flex()
            .gap_2()
            .flex_shrink_0()
            .m_3()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(theme.warning.opacity(0.6))
            // Opaque, so the steps scrolling underneath never show through.
            .bg(theme.background.blend(theme.warning.opacity(0.16)))
            .shadow_lg()
            .child(div().text_sm().font_semibold().child(if count == 1 {
                "Note on 1 step".to_string()
            } else {
                format!("Shared note on {count} steps")
            }))
            .child(chips)
            .child(Textarea::new(&self.review.note))
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("clear-selection")
                            .ghost()
                            .label("Clear selection")
                            .on_click(cx.listener(|studio, _, _, cx| {
                                studio.review.selected.clear();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("send-note")
                            .primary()
                            .label("Send to planner")
                            .on_click(cx.listener(move |studio, _, window, cx| {
                                studio.send_review_note(&planner, &proposal, window, cx);
                            })),
                    ),
            )
    }

    fn send_review_note(
        &mut self,
        planner_id: &str,
        proposal: &Proposal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let note = self.review.note.read(cx).value().to_string();
        if note.trim().is_empty() {
            self.workspace.error = Some("Write a note before sending it.".to_string());
            cx.notify();
            return;
        }
        let message = note_message(proposal, &self.review.selected, &note);
        let running = self
            .workspace
            .agents
            .live
            .get(planner_id)
            .is_some_and(|live| live.running());
        let command = if running {
            AgentCommand::Send(message)
        } else {
            AgentCommand::StartWith(message)
        };
        self.workspace.command(planner_id, command);
        self.review.selected.clear();
        self.review
            .note
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }
}
