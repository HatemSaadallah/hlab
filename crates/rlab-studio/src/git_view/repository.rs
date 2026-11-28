//! The connected repository: its name and page, the branch, Sync (pull, then push), a
//! warning when commits are not on the remote yet, and the ⋯ menu.

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::git::{self, github};

use super::{Snapshot, card};
use crate::Studio;

impl Studio {
    pub(super) fn repository_card(
        &self,
        snapshot: &Snapshot,
        remote: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme().clone();
        let web = github::web_repo(remote);
        let title = web
            .as_ref()
            .map_or(remote.to_string(), |(slug, _)| slug.clone());
        // Wraps so Sync and ⋯ stay reachable when the middle column is narrow.
        let mut row = div()
            .h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(div().size(px(9.)).rounded_full().bg(theme.success))
            .child(div().font_semibold().child(title));
        if let Some((_, page)) = web.clone() {
            row = row.child(
                div()
                    .id("git-open-github")
                    .text_xs()
                    .text_color(theme.primary)
                    .cursor_pointer()
                    .child("Open on GitHub ↗")
                    .on_click(move |_, _, cx| cx.open_url(&page)),
            );
        }
        row = row
            .child(div().flex_1())
            .child(branch_chip(&snapshot.status.branch, cx))
            .child(self.sync_button(snapshot, cx))
            .child(self.git_button("git-more", "⋯", false, cx, |studio, _, _| {
                studio.git.menu_open = !studio.git.menu_open;
            }));
        let mut section = card(cx).child(row);
        if let Some(note) = sync_note(snapshot) {
            section = section.child(div().text_xs().text_color(theme.warning).child(note));
        }
        if self.git.menu_open {
            section = section.child(self.more_menu(remote, web.map(|(_, page)| page), cx));
        }
        if self.git.changing_remote {
            section = section.child(self.change_remote_row(cx));
        }
        section
    }

    fn sync_button(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Button {
        let status = &snapshot.status;
        let label = match status.upstream {
            Some(_) => format!("↑ {}   ↓ {}   Sync", status.ahead, status.behind),
            None => "Publish branch".to_string(),
        };
        self.git_button("git-sync", label, false, cx, |studio, _, cx| {
            studio.git_background(cx, |root| {
                git::sync(&root).map(|_| "Synced with the remote.".to_string())
            });
        })
        .primary()
    }

    fn more_menu(&self, remote: &str, page: Option<String>, cx: &mut Context<Self>) -> Div {
        let remote = remote.to_string();
        let mut menu = div().h_flex().flex_wrap().gap_1();
        menu = menu
            .child(
                self.git_button("git-pull", "Pull", false, cx, |studio, _, cx| {
                    studio
                        .git_background(cx, |root| git::pull(&root).map(|_| "Pulled.".to_string()));
                }),
            )
            .child(
                self.git_button("git-push", "Push", false, cx, |studio, _, cx| {
                    studio
                        .git_background(cx, |root| git::push(&root).map(|_| "Pushed.".to_string()));
                }),
            )
            .child(
                self.git_button("git-fetch", "Fetch", false, cx, |studio, _, cx| {
                    studio.git_background(cx, |root| {
                        git::fetch(&root).map(|_| "Fetched.".to_string())
                    });
                }),
            )
            .child(self.git_button(
                "git-change-remote",
                "Change remote…",
                false,
                cx,
                |studio, _, _| {
                    studio.git.changing_remote = true;
                    studio.git.menu_open = false;
                },
            ))
            .child(self.git_button(
                "git-remove-remote",
                "Remove remote",
                false,
                cx,
                |studio, _, _| {
                    studio.git.menu_open = false;
                    let root = studio.workspace.root.clone();
                    studio.git_result(
                        github::remove_remote(&root).map(|()| "Removed the remote.".to_string()),
                    );
                },
            ))
            .child(self.git_button(
                "git-copy-remote",
                "Copy remote URL",
                false,
                cx,
                move |studio, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(remote.clone()));
                    studio.git.menu_open = false;
                    studio.git.message = Some(("Copied the remote URL.".to_string(), false));
                },
            ));
        if let Some(page) = page {
            menu = menu.child(self.git_button(
                "git-menu-open",
                "Open on GitHub",
                false,
                cx,
                move |studio, _, cx| {
                    studio.git.menu_open = false;
                    cx.open_url(&page);
                },
            ));
        }
        menu
    }

    fn change_remote_row(&self, cx: &mut Context<Self>) -> Div {
        div()
            .h_flex()
            .gap_2()
            .child(div().flex_1().child(Input::new(&self.git.remote_url)))
            .child(
                self.git_button("git-save-remote", "Save", false, cx, |studio, _, cx| {
                    let url = studio.git.remote_url.read(cx).value().trim().to_string();
                    let root = studio.workspace.root.clone();
                    studio.git.changing_remote = false;
                    studio.git_result(
                        git::set_remote(&root, &url).map(|()| "Remote saved.".to_string()),
                    );
                })
                .primary(),
            )
            .child(
                self.git_button("git-cancel-remote", "Cancel", false, cx, |studio, _, _| {
                    studio.git.changing_remote = false;
                }),
            )
    }
}

/// What is not in sync, in words, or nothing when everything is.
fn sync_note(snapshot: &Snapshot) -> Option<String> {
    let status = &snapshot.status;
    if status.upstream.is_none() {
        return Some(format!(
            "The branch {} is not on the remote yet. Publish it to push your commits.",
            status.branch
        ));
    }
    let commits = |n: u32| {
        if n == 1 {
            "1 commit".to_string()
        } else {
            format!("{n} commits")
        }
    };
    match (status.ahead, status.behind) {
        (0, 0) => None,
        (ahead, 0) => Some(format!(
            "{} on this computer are not on the remote yet. Sync pushes them.",
            commits(ahead)
        )),
        (0, behind) => Some(format!(
            "{} on the remote are not here yet. Sync pulls them.",
            commits(behind)
        )),
        (ahead, behind) => Some(format!(
            "{} here and {} on the remote are not in both places. Sync pulls, then pushes.",
            commits(ahead),
            commits(behind)
        )),
    }
}

pub(super) fn branch_chip(branch: &str, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .px_2()
        .py_0p5()
        .rounded_md()
        .bg(theme.muted)
        .text_sm()
        .child(format!("⎇  {branch}"))
}
