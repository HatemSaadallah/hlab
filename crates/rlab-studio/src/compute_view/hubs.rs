//! This computer, Kaggle and Hugging Face in detail.

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;

use super::{Load, Selected, ago, bar, card, size_kb};
use crate::Studio;

const KAGGLE_SETTINGS: &str = "https://www.kaggle.com/settings";

impl Studio {
    fn detail_header(
        &self,
        title: &str,
        which: Selected,
        checked: Option<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(div().text_xl().child(title.to_string()))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(checked.unwrap_or_default()),
            )
            .child(div().flex_1())
            .child(
                Button::new("compute-hub-refresh")
                    .primary()
                    .label("Refresh")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.refresh_compute(&which, cx);
                        cx.notify();
                    })),
            )
    }

    pub(super) fn local_detail(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let checked = match &self.compute.local {
            Some(Load::Ready(_, at)) => Some(format!("checked {}", ago(at))),
            _ => None,
        };
        let detail = div().v_flex().gap_3().child(self.detail_header(
            "This computer",
            Selected::Local,
            checked,
            cx,
        ));
        let snapshot = match &self.compute.local {
            Some(Load::Ready(snapshot, _)) => snapshot,
            Some(Load::Failed(err)) => {
                return detail.child(div().text_sm().text_color(theme.danger).child(err.clone()));
            }
            _ => {
                return detail.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Reading…"),
                );
            }
        };
        let mut gpus = card(cx).child(div().font_semibold().child("GPUs"));
        if snapshot.gpus.is_empty() {
            gpus = gpus.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No NVIDIA GPU found (nvidia-smi gave nothing)."),
            );
        }
        for gpu in &snapshot.gpus {
            let used = gpu.mem_used_mib / gpu.mem_total_mib.max(1.0);
            gpus = gpus.child(
                div()
                    .h_flex()
                    .gap_3()
                    .items_center()
                    .text_sm()
                    .child(div().child(gpu.name.clone()))
                    .child(bar(gpu.util_percent / 100.0, theme.info, 90., cx))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("{:.0}% busy", gpu.util_percent)),
                    )
                    .child(bar(used, theme.success, 90., cx))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{:.1} of {:.1} GiB",
                                gpu.mem_used_mib / 1024.0,
                                gpu.mem_total_mib / 1024.0
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("{:.0} °C · {:.0} W", gpu.temp_c, gpu.power_w)),
                    ),
            );
        }
        let memory_used = snapshot
            .mem_total_kb
            .saturating_sub(snapshot.mem_available_kb);
        let disk_used = snapshot.disk_total_kb.saturating_sub(snapshot.disk_free_kb);
        let low_disk = snapshot.disk_free_kb < 10 * 1_048_576;
        let meters = card(cx)
            .child(meter_row(
                "Memory",
                memory_used,
                snapshot.mem_total_kb,
                false,
                cx,
            ))
            .child(meter_row(
                "Disk (this project's drive)",
                disk_used,
                snapshot.disk_total_kb,
                low_disk,
                cx,
            ));
        detail.child(gpus).child(meters)
    }

    pub(super) fn kaggle_detail(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let checked = match &self.compute.kaggle {
            Some(Load::Ready(_, at)) => Some(format!("checked {}", ago(at))),
            _ => None,
        };
        let detail = div().v_flex().gap_3().child(self.detail_header(
            "Kaggle",
            Selected::Kaggle,
            checked,
            cx,
        ));
        let kaggle = match &self.compute.kaggle {
            Some(Load::Ready(kaggle, _)) => kaggle,
            Some(Load::Failed(err)) => {
                return detail.child(
                    div()
                        .text_sm()
                        .text_color(theme.danger)
                        .child(format!("{err}. Is the kaggle CLI installed and signed in?")),
                );
            }
            _ => {
                return detail.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Reading…"),
                );
            }
        };
        let account = kaggle.username.clone().map_or(
            "No username in the Kaggle CLI's settings.".to_string(),
            |name| format!("Signed in as {name} (kaggle CLI)"),
        );
        let quota =
            card(cx)
                .child(div().font_semibold().child("Weekly GPU and TPU hours"))
                .child(div().text_xs().text_color(theme.muted_foreground).child(
                    "Kaggle shows how many hours are left only on its website, not to tools.",
                ))
                .child(
                    Button::new("kaggle-settings")
                        .ghost()
                        .small()
                        .label("Open Kaggle settings ↗")
                        .on_click(|_, _, cx| cx.open_url(KAGGLE_SETTINGS)),
                );
        let mut notebooks = card(cx).child(
            div()
                .font_semibold()
                .child(format!("Notebooks ({})", kaggle.notebooks.len())),
        );
        for item in &kaggle.notebooks {
            notebooks = notebooks.child(item_row(&item.title, &format!("ran {}", item.when), cx));
        }
        let mut datasets = card(cx).child(
            div()
                .font_semibold()
                .child(format!("Datasets ({})", kaggle.datasets.len())),
        );
        for item in &kaggle.datasets {
            let size = item
                .size
                .map_or(String::new(), |bytes| size_kb(bytes / 1024));
            datasets = datasets.child(item_row(
                &item.title,
                &format!("{size} · updated {}", item.when),
                cx,
            ));
        }
        detail
            .child(div().text_sm().child(account))
            .child(quota)
            .child(notebooks)
            .child(datasets)
    }

    pub(super) fn hugging_face_detail(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let checked = match &self.compute.hugging_face {
            Some(Load::Ready(_, at)) => Some(format!("checked {}", ago(at))),
            _ => None,
        };
        let detail = div().v_flex().gap_3().child(self.detail_header(
            "Hugging Face",
            Selected::HuggingFace,
            checked,
            cx,
        ));
        let account = match &self.compute.hugging_face {
            Some(Load::Ready(Some(account), _)) => account,
            Some(Load::Ready(None, _)) => {
                return detail.child(div().text_sm().child("No Hugging Face token on this computer. Sign in with `hf auth login` (or `huggingface-cli login`) in a terminal."));
            }
            Some(Load::Failed(err)) => {
                return detail.child(div().text_sm().text_color(theme.danger).child(err.clone()));
            }
            _ => {
                return detail.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Reading…"),
                );
            }
        };
        let page = format!("https://huggingface.co/{}", account.username);
        let orgs = if account.organizations.is_empty() {
            "no organizations".to_string()
        } else {
            account.organizations.join(", ")
        };
        detail
            .child(
                div()
                    .text_sm()
                    .child(format!("Signed in as {} · {orgs}", account.username)),
            )
            .child(
                card(cx)
                    .child(div().font_semibold().child("Your repositories"))
                    .child(
                        div()
                            .h_flex()
                            .gap_6()
                            .text_sm()
                            .child(format!("models · {}", account.models))
                            .child(format!("datasets · {}", account.datasets))
                            .child(format!("spaces · {}", account.spaces)),
                    )
                    .child(
                        Button::new("hf-open")
                            .ghost()
                            .small()
                            .label("Open on Hugging Face ↗")
                            .on_click(move |_, _, cx| cx.open_url(&page)),
                    ),
            )
    }
}

fn item_row(title: &str, meta: &str, cx: &App) -> Div {
    div()
        .h_flex()
        .gap_2()
        .text_sm()
        .child(div().flex_1().min_w_0().truncate().child(title.to_string()))
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(meta.to_string()),
        )
}

fn meter_row(label: &str, used_kb: u64, total_kb: u64, warn: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let color = if warn { theme.warning } else { theme.success };
    div()
        .h_flex()
        .gap_3()
        .items_center()
        .text_sm()
        .child(div().w(px(200.)).child(label.to_string()))
        .child(bar(
            used_kb as f32 / total_kb.max(1) as f32,
            color,
            160.,
            cx,
        ))
        .child(
            div()
                .text_xs()
                .text_color(if warn {
                    theme.warning
                } else {
                    theme.muted_foreground
                })
                .child(format!(
                    "{} free of {}",
                    size_kb(total_kb.saturating_sub(used_kb)),
                    size_kb(total_kb)
                )),
        )
}
