//! Browsing a target's work folder over ssh: folders open in place, files show their
//! last lines, and the path above goes back up.

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::compute::files;

use super::{Load, card};
use crate::Studio;

/// Lines of a file shown in the preview.
const PREVIEW_LINES: usize = 40;

impl Studio {
    pub(super) fn remote_files(&self, name: &str, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let Some(target) = self.target(name) else {
            return div();
        };
        let root = target.workdir.clone().unwrap_or_else(|| "~".to_string());
        let browse = self.compute.browse.get(name);
        let path = browse.map(|b| b.path.clone()).unwrap_or_default();
        let mut crumbs = div()
            .h_flex()
            .gap_1()
            .items_center()
            .text_sm()
            .child(self.crumb(name, &root, 0, cx));
        for (depth, part) in path.iter().enumerate() {
            crumbs = crumbs
                .child(div().text_color(theme.muted_foreground).child("/"))
                .child(self.crumb(name, part, depth + 1, cx));
        }
        let ssh = format!("ssh {}", target.host.clone().unwrap_or_default());
        let mut section = card(cx).child(
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .child(div().font_semibold().child("Files"))
                .child(crumbs)
                .child(div().flex_1())
                .child(
                    Button::new("compute-copy-ssh")
                        .ghost()
                        .small()
                        .label("Copy SSH command")
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(ssh.clone()))
                        }),
                ),
        );
        match browse.and_then(|b| b.entries.as_ref()) {
            None => {
                let open = name.to_string();
                return section.child(
                    Button::new("compute-browse")
                        .small()
                        .label("Show files")
                        .on_click(cx.listener(move |studio, _, _, cx| {
                            studio.browse_to(&open, Vec::new(), cx);
                            cx.notify();
                        })),
                );
            }
            Some(Load::Loading) => {
                section = section.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Listing…"),
                )
            }
            Some(Load::Failed(err)) => {
                section = section.child(div().text_sm().text_color(theme.danger).child(err.clone()))
            }
            Some(Load::Ready(entries, _)) => {
                if entries.is_empty() {
                    section = section.child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("Empty folder."),
                    );
                }
                for (index, entry) in entries.iter().enumerate() {
                    section = section.child(self.file_row(name, &path, index, entry, cx));
                }
            }
        }
        if let Some((file, preview)) = browse.and_then(|b| b.preview.as_ref()) {
            let body = match preview {
                Load::Loading => "Reading…".to_string(),
                Load::Failed(err) => err.clone(),
                Load::Ready(text, _) => text.clone(),
            };
            section = section.child(
                div()
                    .v_flex()
                    .p_2()
                    .rounded_md()
                    .bg(theme.background)
                    .font_family("monospace")
                    .text_xs()
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(format!("{file} · last {PREVIEW_LINES} lines")),
                    )
                    .child(body),
            );
        }
        section
    }

    fn crumb(
        &self,
        name: &str,
        label: &str,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (target, label_owned) = (name.to_string(), label.to_string());
        div()
            .id(SharedString::from(format!("crumb-{depth}-{label_owned}")))
            .text_color(cx.theme().primary)
            .cursor_pointer()
            .child(label_owned)
            .on_click(cx.listener(move |studio, _, _, cx| {
                let path = studio
                    .compute
                    .browse
                    .get(&target)
                    .map(|b| b.path[..depth.min(b.path.len())].to_vec())
                    .unwrap_or_default();
                studio.browse_to(&target, path, cx);
                cx.notify();
            }))
    }

    fn file_row(
        &self,
        name: &str,
        path: &[String],
        index: usize,
        entry: &files::Entry,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let (target, path_here, file_name, is_dir) = (
            name.to_string(),
            path.to_vec(),
            entry.name.clone(),
            entry.is_dir,
        );
        let size = if entry.is_dir {
            "—".to_string()
        } else {
            human(entry.size)
        };
        div()
            .id(SharedString::from(format!("file-{index}")))
            .h_flex()
            .gap_2()
            .px_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|style| style.bg(theme.muted))
            .text_sm()
            .child(
                div()
                    .w(px(12.))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(if entry.is_dir { "▸" } else { "·" }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if entry.is_dir {
                        theme.primary
                    } else {
                        theme.foreground
                    })
                    .child(entry.name.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(size),
            )
            .child(
                div()
                    .w(px(120.))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(entry.modified.clone()),
            )
            .on_click(cx.listener(move |studio, _, _, cx| {
                if is_dir {
                    let mut next = path_here.clone();
                    next.push(file_name.clone());
                    studio.browse_to(&target, next, cx);
                } else {
                    studio.preview_file(&target, &path_here, &file_name, cx);
                }
                cx.notify();
            }))
    }

    fn remote_path(&self, name: &str, path: &[String]) -> Option<(String, String)> {
        let target = self.target(name)?;
        let mut full = target.workdir.clone().unwrap_or_else(|| ".".to_string());
        for part in path {
            full = format!("{}/{part}", full.trim_end_matches('/'));
        }
        Some((target.host.clone()?, full))
    }

    fn browse_to(&mut self, name: &str, path: Vec<String>, cx: &mut Context<Self>) {
        let Some((host, full)) = self.remote_path(name, &path) else {
            return;
        };
        let browse = self.compute.browse.entry(name.to_string()).or_default();
        browse.path = path;
        browse.entries = Some(Load::Loading);
        browse.preview = None;
        let key = name.to_string();
        self.in_background(
            cx,
            move || files::list(&host, &full),
            move |panel, load| {
                panel.browse.entry(key).or_default().entries = Some(load);
            },
        );
    }

    fn preview_file(&mut self, name: &str, path: &[String], file: &str, cx: &mut Context<Self>) {
        let mut with_file = path.to_vec();
        with_file.push(file.to_string());
        let Some((host, full)) = self.remote_path(name, &with_file) else {
            return;
        };
        self.compute
            .browse
            .entry(name.to_string())
            .or_default()
            .preview = Some((file.to_string(), Load::Loading));
        let (key, shown) = (name.to_string(), file.to_string());
        self.in_background(
            cx,
            move || files::tail(&host, &full, PREVIEW_LINES),
            move |panel, load| {
                panel.browse.entry(key).or_default().preview = Some((shown, load));
            },
        );
    }
}

fn human(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", bytes as f64 / 1_073_741_824.0),
    }
}
