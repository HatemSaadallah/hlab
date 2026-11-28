//! A cluster's free capacity, its nodes and its storage, as cards.

use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::compute::slurm::Snapshot;

use super::{bar, card, size_kb};

pub(super) fn capacity(snapshot: &Snapshot, cx: &App) -> Div {
    let theme = cx.theme();
    let tile = |title: &str, big: String, small: String| {
        card(cx)
            .flex_1()
            .min_w(px(170.))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(title.to_string()),
            )
            .child(div().text_xl().child(big))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(small),
            )
    };
    let gpus = snapshot.gpus();
    let free: u32 = gpus.values().map(|c| c.total.saturating_sub(c.used)).sum();
    let total: u32 = gpus.values().map(|c| c.total).sum();
    let mut gpu_tile = tile(
        "GPUs free",
        format!("{free} of {total}"),
        format!("partition {}", snapshot.partition),
    );
    for (kind, count) in &gpus {
        let left = count.total.saturating_sub(count.used);
        let color = if left == 0 {
            theme.danger
        } else {
            theme.success
        };
        gpu_tile = gpu_tile.child(
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .text_xs()
                .child(div().w(px(64.)).child(kind.clone()))
                .child(bar(left as f32 / count.total.max(1) as f32, color, 70., cx))
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(format!("{left} / {}", count.total)),
                ),
        );
    }
    let cpus_free: u32 = snapshot
        .nodes
        .iter()
        .map(|n| n.cpus_total.saturating_sub(n.cpus_alloc))
        .sum();
    let cpus_total: u32 = snapshot.nodes.iter().map(|n| n.cpus_total).sum();
    let mem_free: u64 = snapshot.nodes.iter().map(|n| n.mem_free_mb).sum();
    let mem_total: u64 = snapshot.nodes.iter().map(|n| n.mem_total_mb).sum();
    let reasons: Vec<String> = snapshot
        .pending_reasons
        .iter()
        .take(3)
        .map(|(why, n)| format!("{why} {n}"))
        .collect();
    div()
        .h_flex()
        .flex_wrap()
        .gap_3()
        .child(gpu_tile)
        .child(tile(
            "CPUs free",
            format!("{cpus_free} of {cpus_total}"),
            format!("{} nodes", snapshot.nodes.len()),
        ))
        .child(tile(
            "Memory free to allocate",
            size_kb(mem_free * 1024),
            format!("of {}", size_kb(mem_total * 1024)),
        ))
        .child(tile(
            "Queue",
            format!(
                "{} running · {} waiting",
                snapshot.running, snapshot.pending
            ),
            if reasons.is_empty() {
                String::new()
            } else {
                format!("waiting on: {}", reasons.join(" · "))
            },
        ))
}

pub(super) fn nodes(snapshot: &Snapshot, cx: &App) -> Div {
    let theme = cx.theme();
    let mut section = card(cx)
        .flex_1()
        .min_w_0()
        .child(div().font_semibold().child("Nodes"));
    for node in &snapshot.nodes {
        let free: Vec<String> = node
            .gpus
            .iter()
            .filter(|(_, c)| c.total > c.used)
            .map(|(kind, c)| format!("{kind}×{}", c.total - c.used))
            .collect();
        let healthy = node.state.starts_with("mix")
            || node.state.starts_with("idle")
            || node.state.starts_with("alloc");
        let state_color = if node.state.contains("drain") || node.state.contains("down") {
            theme.danger
        } else if healthy {
            theme.success
        } else {
            theme.warning
        };
        section = section.child(
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .text_xs()
                .child(div().size(px(7.)).rounded_full().bg(state_color))
                .child(div().w(px(64.)).text_sm().child(node.name.clone()))
                .child(bar(
                    node.cpus_alloc as f32 / node.cpus_total.max(1) as f32,
                    theme.info,
                    60.,
                    cx,
                ))
                .child(div().text_color(theme.muted_foreground).child(format!(
                    "{}/{} CPUs · {} free",
                    node.cpus_alloc,
                    node.cpus_total,
                    size_kb(node.mem_free_mb * 1024)
                )))
                .child(div().flex_1())
                .child(
                    div()
                        .text_color(if free.is_empty() {
                            theme.muted_foreground
                        } else {
                            theme.success
                        })
                        .child(if free.is_empty() {
                            "no GPU free".to_string()
                        } else {
                            format!("free {}", free.join(" · "))
                        }),
                ),
        );
    }
    section
}

pub(super) fn storage(snapshot: &Snapshot, cx: &App) -> Div {
    let theme = cx.theme();
    let mut section = card(cx).child(div().font_semibold().child("Storage"));
    if let Some(storage) = &snapshot.storage {
        section = section.child(
            div()
                .h_flex()
                .gap_3()
                .items_center()
                .text_sm()
                .child(div().child(storage.mount.clone()))
                .child(bar(
                    storage.used_kb as f32 / storage.size_kb.max(1) as f32,
                    theme.success,
                    160.,
                    cx,
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "{} of {} used",
                            size_kb(storage.used_kb),
                            size_kb(storage.size_kb)
                        )),
                ),
        );
    }
    let folder = snapshot
        .workdir_kb
        .map_or("The rlab work folder is not there yet.".to_string(), |kb| {
            format!("Your rlab folder: {}", size_kb(kb))
        });
    section.child(div().text_xs().child(folder)).child(
        div().text_xs().text_color(theme.muted_foreground).child(
            "This is the disk your home folder is on; rlab does not read per-user quotas yet.",
        ),
    )
}
