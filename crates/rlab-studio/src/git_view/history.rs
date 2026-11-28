//! Automatic commits and pushes, and the most recent commits.

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::git::Commit;
use rlab_core::project::settings::{self, GitSettings};

use super::{Snapshot, card};
use crate::Studio;

impl Studio {
    pub(super) fn automation_card(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let current = snapshot.settings.clone();
        let commit_label = if current.auto_commit {
            "Auto-commit: on"
        } else {
            "Auto-commit: off"
        };
        let push_label = if current.auto_push {
            "Auto-push: on"
        } else {
            "Auto-push: off"
        };
        let (toggle_commit, toggle_push) = (current.clone(), current.clone());
        let commit = self.git_button(
            "git-auto-commit",
            commit_label,
            false,
            cx,
            move |studio, _, _| {
                let mut next = toggle_commit.clone();
                next.auto_commit = !next.auto_commit;
                studio.save_git_settings(&next);
            },
        );
        let push = self.git_button(
            "git-auto-push",
            push_label,
            false,
            cx,
            move |studio, _, _| {
                let mut next = toggle_push.clone();
                next.auto_push = !next.auto_push;
                studio.save_git_settings(&next);
            },
        );
        let explain = if current.auto_push {
            "Each substep is committed and pushed when it passes its check."
        } else {
            "Each substep is committed when it passes its check. With auto-push off, Sync puts commits on the remote."
        };
        card(cx).child(
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .child(if current.auto_commit {
                    commit.primary()
                } else {
                    commit
                })
                .child(if current.auto_push {
                    push.primary()
                } else {
                    push
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(explain),
                ),
        )
    }

    fn save_git_settings(&mut self, next: &GitSettings) {
        let root = self.workspace.root.clone();
        self.git_result(
            settings::save_git(&root, next).map(|()| "Git settings saved.".to_string()),
        );
    }
}

pub(super) fn recent_commits(log: &[Commit], cx: &App) -> Div {
    let theme = cx.theme();
    let mut list = div()
        .v_flex()
        .gap_1()
        .child(div().font_semibold().child("Recent commits"));
    for commit in log {
        list = list.child(
            div()
                .h_flex()
                .gap_3()
                .text_sm()
                .child(
                    div()
                        .w(px(70.))
                        .font_family("monospace")
                        .text_color(theme.muted_foreground)
                        .child(commit.hash.clone()),
                )
                .child(div().flex_1().truncate().child(commit.subject.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(commit.when.clone()),
                ),
        );
    }
    list
}
