//! One cluster account in detail: free capacity, the account's limits and use, other
//! accounts on the same cluster, nodes, jobs (rlab's linked to their substep, cancel asked
//! twice), recent jobs, storage and files.

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::compute::slurm::Snapshot;
use rlab_core::types::TargetKind;

use super::capacity::{capacity, nodes, storage};
use super::{Load, Selected, ago, bar, card};
use crate::Studio;

impl Studio {
    pub(super) fn target_detail(&self, name: &str, cx: &mut Context<Self>) -> Div {
        let Some(target) = self.target(name).cloned() else {
            return div().child("This target is no longer in targets.toml.");
        };
        let mut detail = div()
            .v_flex()
            .gap_3()
            .child(self.target_header(name, &target, cx))
            .children(self.vpn_strip(name, &target, cx));
        if target.kind != TargetKind::Slurm {
            return detail.child(self.remote_files(name, cx));
        }
        match self.compute.slurm.get(name) {
            None | Some(Load::Loading) => detail.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Reading the cluster over SSH…"),
            ),
            Some(Load::Failed(err)) => detail.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(err.clone()),
            ),
            Some(Load::Ready(snapshot, _)) => {
                detail = detail
                    .child(capacity(snapshot, cx))
                    .child(self.limits_card(name, snapshot, cx))
                    .child(nodes(snapshot, cx))
                    .child(self.jobs_card(name, snapshot, cx))
                    .child(storage(snapshot, cx));
                detail.child(self.remote_files(name, cx))
            }
        }
    }

    fn target_header(
        &self,
        name: &str,
        target: &rlab_core::runs::targets::Target,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme().clone();
        let checked = match self.compute.slurm.get(name) {
            Some(Load::Ready(_, at)) => format!("checked {}", ago(at)),
            _ => String::new(),
        };
        let title = target
            .label
            .clone()
            .map_or(name.to_string(), |label| format!("{label} · {name}"));
        let (refresh_name, edit_name, remove_name) =
            (name.to_string(), name.to_string(), name.to_string());
        let mut header = div()
            .h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(div().text_xl().child(title))
            .child(
                div()
                    .px_2()
                    .rounded_full()
                    .bg(theme.info.opacity(0.15))
                    .text_xs()
                    .text_color(theme.info)
                    .child(target.kind.label()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "{} · {checked}",
                        target.host.clone().unwrap_or_default()
                    )),
            )
            .child(div().flex_1())
            .child(
                Button::new("compute-edit")
                    .ghost()
                    .label("Edit")
                    .on_click(cx.listener(move |studio, _, window, cx| {
                        studio.open_target_form(Some(edit_name.clone()), window, cx);
                        cx.notify();
                    })),
            );
        header = if self.compute.confirm_remove.as_deref() == Some(name) {
            header
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.danger)
                        .child("Remove this target?"),
                )
                .child(
                    Button::new("compute-remove-yes")
                        .danger()
                        .label("Remove")
                        .on_click(cx.listener(move |studio, _, _, cx| {
                            studio.remove_target(&remove_name);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("compute-remove-no")
                        .ghost()
                        .label("Keep")
                        .on_click(cx.listener(|studio, _, _, cx| {
                            studio.compute.confirm_remove = None;
                            cx.notify();
                        })),
                )
        } else {
            let ask = name.to_string();
            header.child(
                Button::new("compute-remove")
                    .ghost()
                    .label("Remove")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.compute.confirm_remove = Some(ask.clone());
                        cx.notify();
                    })),
            )
        };
        header.child(
            Button::new("compute-refresh")
                .primary()
                .label("Refresh")
                .on_click(cx.listener(move |studio, _, _, cx| {
                    studio.refresh_compute(&Selected::Target(refresh_name.clone()), cx);
                    cx.notify();
                })),
        )
    }

    fn limits_card(&self, name: &str, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let (gpus, cpus, jobs) = snapshot.in_use();
        let mut section = card(cx);
        let Some(limits) = &snapshot.limits else {
            return section.child(
                div()
                    .text_sm()
                    .child("The cluster did not report limits for this account."),
            );
        };
        let mut head = div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(div().font_semibold().child("Your limits"))
            .child(
                div()
                    .px_2()
                    .rounded_full()
                    .bg(theme.info.opacity(0.15))
                    .text_xs()
                    .text_color(theme.info)
                    .child(format!("QoS {}", limits.qos)),
            );
        if let Some(share) = snapshot.fairshare {
            let low = share < 0.25;
            let text = if low {
                format!("Fair-share {share:.3}: recent use lowers this account's priority")
            } else {
                format!("Fair-share {share:.3}")
            };
            head = head.child(div().flex_1()).child(
                div()
                    .text_xs()
                    .text_color(if low {
                        theme.warning
                    } else {
                        theme.muted_foreground
                    })
                    .child(text),
            );
        }
        let meter = |label: &str, used: u32, max: Option<u32>| {
            let max_text = max.map_or("no limit".to_string(), |max| max.to_string());
            let fraction = max.map_or(0.0, |max| used as f32 / max.max(1) as f32);
            let color = if fraction >= 1.0 {
                theme.danger
            } else if fraction >= 0.5 {
                theme.warning
            } else {
                theme.success
            };
            div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .child(format!("{used} of {max_text} in use")),
                )
                .child(bar(fraction, color, 140., cx))
        };
        let row = div()
            .h_flex()
            .flex_wrap()
            .gap_6()
            .child(meter("GPUs", gpus, limits.max_gpus))
            .child(meter("CPUs", cpus, limits.max_cpus))
            .child(meter("Running jobs", jobs, limits.max_jobs))
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("Wall time per job"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .child(limits.max_wall.clone().unwrap_or_else(|| "no limit".into())),
                    ),
            );
        section = section.child(head).child(row);
        match self.sibling_accounts(name, cx) {
            Some(siblings) => section.child(siblings),
            None => section,
        }
    }

    /// Other accounts on the same machine: their own limits add to what can run.
    fn sibling_accounts(&self, name: &str, cx: &mut Context<Self>) -> Option<Div> {
        let machine = |host: &str| host.rsplit('@').next().unwrap_or(host).to_string();
        let mine = machine(self.target(name)?.host.as_deref()?);
        let Some(Ok(all)) = &self.compute.targets else {
            return None;
        };
        let theme = cx.theme().clone();
        let mut row = div().h_flex().flex_wrap().gap_2().items_center().child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("Also on this cluster:"),
        );
        let mut any = false;
        for (other, target) in all.iter().filter(|(other, t)| {
            other.as_str() != name && t.host.as_deref().map(machine) == Some(mine.clone())
        }) {
            any = true;
            let label = target.label.clone().unwrap_or_else(|| other.clone());
            let summary = match self.compute.slurm.get(other) {
                Some(Load::Ready(snapshot, _)) => {
                    let (gpus, _, jobs) = snapshot.in_use();
                    let max = snapshot
                        .limits
                        .as_ref()
                        .and_then(|l| l.max_gpus)
                        .map_or("?".to_string(), |m| m.to_string());
                    let jobs = if jobs == 1 {
                        "1 job".to_string()
                    } else {
                        format!("{jobs} jobs")
                    };
                    format!("{label}: {gpus} of {max} GPUs, {jobs}")
                }
                _ => format!("{label}: open to read"),
            };
            let pick = other.clone();
            row = row.child(
                div()
                    .id(SharedString::from(format!("sibling-{other}")))
                    .px_2()
                    .rounded_md()
                    .bg(theme.muted)
                    .text_xs()
                    .cursor_pointer()
                    .child(summary)
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.select_compute(Selected::Target(pick.clone()), cx);
                        cx.notify();
                    })),
            );
        }
        any.then_some(row)
    }
}
