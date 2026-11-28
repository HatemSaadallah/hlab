//! One account's Slurm jobs: running and waiting ones (rlab's linked to their substep,
//! others marked as outside rlab), recent finished ones, and cancelling (asked twice).

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::compute::slurm::{Job, Snapshot};

use super::{Load, card};
use crate::Studio;

impl Studio {
    pub(super) fn jobs_card(&self, name: &str, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let mut section = card(cx).flex_1().min_w_0().child(
            div()
                .h_flex()
                .child(div().flex_1().font_semibold().child("Your jobs"))
                .child(
                    div()
                        .id("compute-recent")
                        .text_xs()
                        .text_color(theme.primary)
                        .cursor_pointer()
                        .child(if self.compute.recent_open {
                            "Recent ▾"
                        } else {
                            "Recent ▸"
                        })
                        .on_click(cx.listener(|studio, _, _, cx| {
                            studio.compute.recent_open = !studio.compute.recent_open;
                            cx.notify();
                        })),
                ),
        );
        if snapshot.jobs.is_empty() {
            section = section.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No jobs running or waiting."),
            );
        }
        for job in &snapshot.jobs {
            section = section.child(self.job_row(name, job, cx));
        }
        if self.compute.recent_open {
            for job in snapshot.recent.iter().rev() {
                section = section.child(
                    div()
                        .h_flex()
                        .gap_2()
                        .text_xs()
                        .child(
                            div()
                                .text_color(if job.state == "COMPLETED" {
                                    theme.success
                                } else {
                                    theme.danger
                                })
                                .child(job.state.to_lowercase()),
                        )
                        .child(div().child(job.name.clone()))
                        .child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(format!("{} · {}", job.id, job.elapsed)),
                        ),
                );
            }
        }
        section
    }

    fn job_row(&self, name: &str, job: &Job, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let running = job.state == "RUNNING";
        let color = if running {
            theme.success
        } else {
            theme.warning
        };
        // rlab names its jobs after the substep's card, e.g. `r0010-smoke-run-r3`.
        let card = self.workspace.project.as_ref().and_then(|project| {
            project
                .cards
                .iter()
                .find(|card| job.name.starts_with(&card.meta.id))
        });
        let detail = if running {
            format!(
                "{} of {} · {} · {} CPUs · {}",
                job.elapsed, job.limit, job.gres, job.cpus, job.where_or_why
            )
        } else {
            format!(
                "waiting: {} · {} · {} CPUs",
                job.where_or_why, job.gres, job.cpus
            )
        };
        let mut top = div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .px_2()
                    .rounded_full()
                    .bg(color.opacity(0.15))
                    .text_xs()
                    .text_color(color)
                    .child(job.state.to_lowercase()),
            )
            .child(div().text_sm().child(job.name.clone()))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(job.id.clone()),
            );
        top = match card {
            Some(card) => {
                let id = card.meta.id.clone();
                top.child(
                    div()
                        .id(SharedString::from(format!("job-card-{}", job.id)))
                        .text_xs()
                        .text_color(theme.primary)
                        .cursor_pointer()
                        .child(format!("→ {}", card.meta.title))
                        .on_click(cx.listener(move |studio, _, _, cx| {
                            studio.workspace.select_card(&id);
                            cx.notify();
                        })),
                )
            }
            None => top.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("outside rlab"),
            ),
        };
        top = top
            .child(div().flex_1())
            .child(self.cancel_button(name, &job.id, cx));
        div().v_flex().gap_0p5().child(top).child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(detail),
        )
    }

    fn cancel_button(&self, name: &str, id: &str, cx: &mut Context<Self>) -> Div {
        let (target, job) = (name.to_string(), id.to_string());
        if self.compute.confirm_cancel.as_deref() != Some(id) {
            return div().child(
                Button::new(SharedString::from(format!("cancel-{id}")))
                    .ghost()
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.compute.confirm_cancel = Some(job.clone());
                        cx.notify();
                    })),
            );
        }
        div()
            .h_flex()
            .gap_1()
            .child(
                Button::new(SharedString::from(format!("cancel-yes-{id}")))
                    .danger()
                    .small()
                    .label("Cancel job")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.cancel_job(&target, &job, cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new(SharedString::from(format!("cancel-no-{id}")))
                    .ghost()
                    .small()
                    .label("Keep")
                    .on_click(cx.listener(|studio, _, _, cx| {
                        studio.compute.confirm_cancel = None;
                        cx.notify();
                    })),
            )
    }

    fn cancel_job(&mut self, name: &str, id: &str, cx: &mut Context<Self>) {
        self.compute.confirm_cancel = None;
        let Some(host) = self.target(name).and_then(|target| target.host.clone()) else {
            return;
        };
        let (job, refresh) = (id.to_string(), name.to_string());
        self.in_background(
            cx,
            move || rlab_core::compute::files::cancel_job(&host, &job),
            move |panel, load| {
                panel.message = Some(match load {
                    Load::Ready(..) => ("Cancelled the job.".to_string(), false),
                    Load::Failed(err) => (err, true),
                    Load::Loading => return,
                });
                // Read the cluster again so the job list shows the cancellation.
                panel.slurm.remove(&refresh);
            },
        );
    }
}
