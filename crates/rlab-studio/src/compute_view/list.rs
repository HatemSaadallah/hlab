//! The list of compute on the left: every target (labelled, e.g. whose account it is),
//! this computer, Kaggle and Hugging Face, with a one-line status each, and Add compute.

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::runs::targets::{self, Target};

use super::{Load, Selected};
use crate::Studio;

impl Studio {
    pub(super) fn target_list(&self, selected: &Selected, cx: &mut Context<Self>) -> Div {
        let mut list = div()
            .v_flex()
            .gap_2()
            .w(px(250.))
            .flex_shrink_0()
            .child(div().text_lg().child("Compute"));
        match &self.compute.targets {
            Some(Err(err)) => {
                list = list.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(format!("targets.toml: {err}")),
                )
            }
            Some(Ok(all)) => {
                // The built-in `local` target is "This computer" below.
                for (name, target) in all
                    .iter()
                    .filter(|(name, _)| name.as_str() != targets::LOCAL)
                {
                    let (title, line) = target_text(name, target);
                    let status = self.target_status(name);
                    list = list.child(self.list_card(
                        Selected::Target(name.clone()),
                        title,
                        line,
                        status,
                        selected,
                        cx,
                    ));
                }
            }
            None => {}
        }
        let local = self.local_status();
        list = list
            .child(self.list_card(
                Selected::Local,
                "This computer".into(),
                "Local GPU, memory and disk".into(),
                local,
                selected,
                cx,
            ))
            .child(self.list_card(
                Selected::Kaggle,
                "Kaggle".into(),
                "Notebooks and datasets".into(),
                hub_status(self.compute.kaggle.as_ref().map(load_state)),
                selected,
                cx,
            ))
            .child(self.list_card(
                Selected::HuggingFace,
                "Hugging Face".into(),
                "Hub account and repositories".into(),
                hub_status(self.compute.hugging_face.as_ref().map(load_state)),
                selected,
                cx,
            ));
        list.child(
            Button::new("compute-add")
                .label("+ Add compute")
                .on_click(cx.listener(|studio, _, window, cx| {
                    studio.open_target_form(None, window, cx);
                    cx.notify();
                })),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("A Slurm cluster or an SSH server, reached with your SSH key."),
        )
    }

    fn list_card(
        &self,
        which: Selected,
        title: String,
        line: String,
        status: (String, Status),
        selected: &Selected,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let active = &which == selected;
        let color = match status.1 {
            Status::Good => theme.success,
            Status::Warn => theme.warning,
            Status::Bad => theme.danger,
            Status::Unknown => theme.muted_foreground,
        };
        let id = SharedString::from(format!("compute-item-{title}"));
        div()
            .id(id)
            .v_flex()
            .gap_0p5()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(if active { theme.primary } else { theme.border })
            .bg(if active { theme.muted } else { theme.secondary })
            .cursor_pointer()
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().size(px(8.)).rounded_full().bg(color))
                    .child(div().font_semibold().text_sm().child(title)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(line),
            )
            .child(div().text_xs().text_color(color).child(status.0))
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.select_compute(which.clone(), cx);
                cx.notify();
            }))
    }

    fn target_status(&self, name: &str) -> (String, Status) {
        if let Some(problem) = self.vpn_problem(name) {
            return (problem, Status::Warn);
        }
        match self.compute.slurm.get(name) {
            None => ("Not read yet".into(), Status::Unknown),
            Some(Load::Loading) => ("Reading…".into(), Status::Unknown),
            Some(Load::Failed(_)) => ("Could not connect".into(), Status::Bad),
            Some(Load::Ready(snapshot, _)) => {
                let free: u32 = snapshot
                    .gpus()
                    .values()
                    .map(|count| count.total.saturating_sub(count.used))
                    .sum();
                let (_, _, jobs) = snapshot.in_use();
                let status = if free > 0 { Status::Good } else { Status::Warn };
                let jobs = match jobs {
                    0 => "no jobs of yours running".to_string(),
                    1 => "1 of your jobs running".to_string(),
                    n => format!("{n} of your jobs running"),
                };
                (format!("{free} GPUs free · {jobs}"), status)
            }
        }
    }

    fn local_status(&self) -> (String, Status) {
        match &self.compute.local {
            Some(Load::Ready(snapshot, _)) => {
                let low_disk = snapshot.disk_free_kb < 10 * 1_048_576;
                let disk = super::size_kb(snapshot.disk_free_kb);
                (
                    format!("{disk} disk free"),
                    if low_disk { Status::Warn } else { Status::Good },
                )
            }
            Some(Load::Failed(_)) => ("Could not read".into(), Status::Bad),
            _ => ("Not read yet".into(), Status::Unknown),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Status {
    Good,
    Warn,
    Bad,
    Unknown,
}

/// `Some(true)` when read, `Some(false)` when it failed, `None` before or while reading.
fn load_state<T>(load: &Load<T>) -> Option<bool> {
    match load {
        Load::Ready(..) => Some(true),
        Load::Failed(_) => Some(false),
        Load::Loading => None,
    }
}

fn hub_status(state: Option<Option<bool>>) -> (String, Status) {
    match state.flatten() {
        Some(true) => ("Connected".into(), Status::Good),
        Some(false) => ("Could not read".into(), Status::Bad),
        None => ("Not read yet".into(), Status::Unknown),
    }
}

/// "Hatem · hpc" and "Slurm · 10.35.5.3" for a labelled cluster target.
fn target_text(name: &str, target: &Target) -> (String, String) {
    let title = match &target.label {
        Some(label) => format!("{label} · {name}"),
        None => name.to_string(),
    };
    let host = target.host.as_deref().unwrap_or("no host");
    let machine = host.rsplit('@').next().unwrap_or(host);
    let mut line = format!("{} · {machine}", target.kind.label());
    if let Some(partition) = &target.partition {
        line.push_str(&format!(" · {partition}"));
    }
    if let Some(vpn) = &target.vpn {
        line.push_str(&format!(" · {} VPN", vpn.client.label()));
    }
    (title, line)
}
