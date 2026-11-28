//! The Compute tab: every place work can run, what it can do right now, and the
//! researcher's limits, jobs and files there. Slurm clusters and SSH servers come from
//! `~/.config/rlab/targets.toml` (added, edited and removed here), plus this computer,
//! Kaggle and Hugging Face. Every read runs in the background and is kept until Refresh.

mod capacity;
mod form;
mod hubs;
mod jobs;
mod list;
mod remote_files;
mod slurm;
mod vpn;

use std::collections::BTreeMap;
use std::time::Instant;

use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::compute::files::Entry;
use rlab_core::compute::{self, hubs::HuggingFace, hubs::Kaggle};
use rlab_core::runs::targets::{self, Target};

use crate::Studio;

/// Something read in the background.
pub enum Load<T> {
    Loading,
    Ready(T, Instant),
    Failed(String),
}

/// What the right-hand side shows.
#[derive(Clone, PartialEq, Eq)]
pub enum Selected {
    Target(String),
    Local,
    Kaggle,
    HuggingFace,
}

/// A remote folder being browsed, relative to the target's work folder.
#[derive(Default)]
pub struct Browse {
    path: Vec<String>,
    entries: Option<Load<Vec<Entry>>>,
    preview: Option<(String, Load<String>)>,
}

#[derive(Default)]
pub struct ComputePanel {
    targets: Option<Result<BTreeMap<String, Target>, String>>,
    /// Each connection's VPN, by connection name.
    vpn_states: BTreeMap<String, Load<rlab_core::runs::vpn::VpnState>>,
    /// Connections defined in the project's own file (the rest are personal).
    in_project: std::collections::BTreeSet<String>,
    selected: Option<Selected>,
    slurm: BTreeMap<String, Load<compute::slurm::Snapshot>>,
    local: Option<Load<compute::local::Snapshot>>,
    kaggle: Option<Load<Kaggle>>,
    hugging_face: Option<Load<Option<HuggingFace>>>,
    browse: BTreeMap<String, Browse>,
    recent_open: bool,
    confirm_cancel: Option<String>,
    confirm_remove: Option<String>,
    form: Option<form::TargetForm>,
    message: Option<(String, bool)>,
}

impl Studio {
    pub fn compute_tab(&mut self, cx: &mut Context<Self>) -> Div {
        if self.compute.targets.is_none() {
            self.reload_targets();
            self.refresh_vpns(cx);
        }
        let selected = self
            .compute
            .selected
            .clone()
            .unwrap_or_else(|| self.first_target());
        self.ensure_loaded(&selected, cx);
        let detail = match &selected {
            Selected::Target(name) => self.target_detail(name, cx),
            Selected::Local => self.local_detail(cx),
            Selected::Kaggle => self.kaggle_detail(cx),
            Selected::HuggingFace => self.hugging_face_detail(cx),
        };
        let mut right = div().v_flex().gap_3().flex_1().min_w_0();
        if let Some((text, error)) = &self.compute.message {
            let theme = cx.theme();
            right = right.child(
                div()
                    .text_sm()
                    .text_color(if *error { theme.danger } else { theme.success })
                    .child(text.clone()),
            );
        }
        right = match self.compute.form.is_some() {
            true => right.child(self.target_form(cx)),
            false => right.child(detail),
        };
        div()
            .h_flex()
            .items_start()
            .gap_4()
            .child(self.target_list(&selected, cx))
            .child(right)
    }

    fn first_target(&self) -> Selected {
        match &self.compute.targets {
            Some(Ok(all)) => all
                .keys()
                .find(|name| name.as_str() != targets::LOCAL)
                .map_or(Selected::Local, |name| Selected::Target(name.clone())),
            _ => Selected::Local,
        }
    }

    /// Read the connections: yours, overlaid with the project's.
    fn reload_targets(&mut self) {
        let root = self.workspace.root.clone();
        let project = targets::project_targets_path(&root);
        let loaded =
            targets::load_for(&root).and_then(|all| Ok((all, targets::read_file(&project)?)));
        match loaded {
            Ok((all, project)) => {
                self.compute.in_project = project.targets.into_keys().collect();
                self.compute.targets = Some(Ok(all));
            }
            Err(err) => self.compute.targets = Some(Err(err.to_string())),
        }
    }

    fn select_compute(&mut self, selected: Selected, cx: &mut Context<Self>) {
        self.compute.selected = Some(selected.clone());
        self.compute.form = None;
        self.compute.confirm_cancel = None;
        self.compute.confirm_remove = None;
        self.compute.message = None;
        self.ensure_loaded(&selected, cx);
    }

    /// Start reading `selected` if nothing has been read for it yet.
    fn ensure_loaded(&mut self, selected: &Selected, cx: &mut Context<Self>) {
        let missing = match selected {
            Selected::Target(name) => !self.compute.slurm.contains_key(name) && self.is_slurm(name),
            Selected::Local => self.compute.local.is_none(),
            Selected::Kaggle => self.compute.kaggle.is_none(),
            Selected::HuggingFace => self.compute.hugging_face.is_none(),
        };
        if missing {
            self.refresh_compute(selected, cx);
        }
        if let Selected::Target(name) = selected {
            for sibling in self.same_cluster(name) {
                if !self.compute.slurm.contains_key(&sibling) {
                    self.refresh_compute(&Selected::Target(sibling), cx);
                }
            }
        }
    }

    /// Other Slurm accounts on the same machine as `name`, which the view shows together.
    fn same_cluster(&self, name: &str) -> Vec<String> {
        let machine = |host: &str| host.rsplit('@').next().unwrap_or(host).to_string();
        let Some(mine) = self
            .target(name)
            .and_then(|t| t.host.as_deref())
            .map(machine)
        else {
            return Vec::new();
        };
        let Some(Ok(all)) = &self.compute.targets else {
            return Vec::new();
        };
        all.iter()
            .filter(|(other, t)| {
                other.as_str() != name
                    && self.is_slurm(other)
                    && t.host.as_deref().map(machine) == Some(mine.clone())
            })
            .map(|(other, _)| other.clone())
            .collect()
    }

    fn is_slurm(&self, name: &str) -> bool {
        self.target(name)
            .is_some_and(|target| target.kind == rlab_core::types::TargetKind::Slurm)
    }

    fn target(&self, name: &str) -> Option<&Target> {
        match &self.compute.targets {
            Some(Ok(all)) => all.get(name),
            _ => None,
        }
    }

    /// Read `selected` again in the background.
    fn refresh_compute(&mut self, selected: &Selected, cx: &mut Context<Self>) {
        match selected.clone() {
            Selected::Target(name) => {
                let Some(target) = self.target(&name).cloned() else {
                    return;
                };
                self.recheck_vpn(&name, cx);
                self.compute.slurm.insert(name.clone(), Load::Loading);
                let key = name.clone();
                self.in_background(
                    cx,
                    // A closed VPN reads as "connect the VPN", not as an ssh timeout.
                    move || {
                        rlab_core::runs::vpn::require(&name, &target)?;
                        compute::slurm::snapshot(&target, &name)
                    },
                    move |panel, load| {
                        panel.slurm.insert(key, load);
                    },
                );
            }
            Selected::Local => {
                self.compute.local = Some(Load::Loading);
                let root = self.workspace.root.clone();
                self.in_background(
                    cx,
                    move || compute::local::snapshot(&root),
                    |panel, load| panel.local = Some(load),
                );
            }
            Selected::Kaggle => {
                self.compute.kaggle = Some(Load::Loading);
                self.in_background(cx, compute::hubs::kaggle_account, |panel, load| {
                    panel.kaggle = Some(load)
                });
            }
            Selected::HuggingFace => {
                self.compute.hugging_face = Some(Load::Loading);
                self.in_background(cx, compute::hubs::hugging_face, |panel, load| {
                    panel.hugging_face = Some(load)
                });
            }
        }
    }

    /// Run `work` off the window's thread and hand its outcome to `store`.
    fn in_background<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> rlab_core::Result<T> + Send + 'static,
        store: impl FnOnce(&mut ComputePanel, Load<T>) + 'static,
    ) {
        let task = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let load = match task.await {
                Ok(value) => Load::Ready(value, Instant::now()),
                Err(err) => Load::Failed(err.to_string()),
            };
            // The window may have closed meanwhile; then there is nothing to update.
            let _ = this.update(cx, |studio, cx| {
                store(&mut studio.compute, load);
                cx.notify();
            });
        })
        .detach();
    }
}

/// A rounded section.
fn card(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .v_flex()
        .gap_2()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
}

/// A thin bar `fraction` full.
fn bar(fraction: f32, color: Hsla, width: f32, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .w(px(width))
        .flex_shrink_0()
        .h(px(7.))
        .rounded_full()
        .bg(theme.muted)
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(color)
                .w(relative(fraction.clamp(0.0, 1.0))),
        )
}

/// Kilobytes as GB or TB.
fn size_kb(kb: u64) -> String {
    let gb = kb as f64 / 1_048_576.0;
    if gb >= 1024.0 {
        format!("{:.1} TB", gb / 1024.0)
    } else {
        format!("{gb:.1} GB")
    }
}

/// How long ago `at` was.
fn ago(at: &Instant) -> String {
    let seconds = at.elapsed().as_secs();
    match seconds {
        0..60 => "just now".to_string(),
        60..3600 => format!("{} min ago", seconds / 60),
        _ => format!("{} h ago", seconds / 3600),
    }
}
