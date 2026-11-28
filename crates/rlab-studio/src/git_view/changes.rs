//! The commit box and the changes: the researcher's own work first, rlab's records
//! (cards, traces, checks) folded below. Clicking a change shows its diff and its
//! actions: stage or unstage, and discard (asked twice).

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rlab_app::agents::{AgentCommand, LEAD_ID};
use rlab_core::git::{self, FileChange};

use super::{Snapshot, card};
use crate::Studio;

/// What the lead is asked when the researcher wants it to write the commit message.
const LEAD_COMMIT_REQUEST: &str = "Look at the project's uncommitted changes (git status and \
git diff), group them sensibly, and commit them with commit_and_push using messages that say \
what changed and why. Leave out anything that looks unfinished, and do not push unless I ask.";

/// rlab's own records: listed apart so they do not bury the researcher's work.
fn is_record(path: &str) -> bool {
    path.starts_with(".rlab/") || path == "research/decision-log.md"
}

impl Studio {
    pub(super) fn commit_card(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let changes = &snapshot.status.changes;
        let staged = changes.iter().filter(|change| change.staged()).count();
        let label = if staged > 0 {
            format!("✓  Commit {staged} staged")
        } else {
            format!("✓  Commit all ({})", changes.len())
        };
        let nothing = changes.is_empty();
        let no_remote = snapshot.remote.is_none();
        let actions = div()
            .h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                self.git_button("git-commit", label, nothing, cx, |studio, window, cx| {
                    studio.commit(window, cx, false)
                })
                .primary(),
            )
            .child(self.git_button(
                "git-commit-sync",
                "Commit & Sync",
                nothing || no_remote,
                cx,
                |studio, window, cx| studio.commit(window, cx, true),
            ))
            .child(self.git_button(
                "git-commit-lead",
                "Write the message with the lead",
                nothing,
                cx,
                |studio, _, _| studio.ask_lead_to_commit(),
            ));
        card(cx)
            .child(Input::new(&self.git.commit_message))
            .child(actions)
    }

    pub(super) fn changes_card(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let (records, work): (Vec<&FileChange>, Vec<&FileChange>) = snapshot
            .status
            .changes
            .iter()
            .partition(|change| is_record(&change.path));
        let mut section =
            card(cx)
                .gap_1()
                .child(group_header("Your work", work.len(), None, true, cx));
        if work.is_empty() {
            section = section.child(
                div()
                    .pl_6()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Nothing to commit."),
            );
        }
        for change in work {
            section = section.child(self.change_row(change, cx));
        }
        let open = self.git.records_open;
        let hint = "cards, traces and checks; rlab commits them as substeps finish";
        let header = div()
            .id("git-records-toggle")
            .cursor_pointer()
            .child(group_header(
                "rlab records",
                records.len(),
                Some(hint),
                open,
                cx,
            ))
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.git.records_open = !studio.git.records_open;
                cx.notify();
            }));
        section = section.child(header);
        if open {
            for change in records {
                section = section.child(self.change_row(change, cx));
            }
        }
        section
    }

    fn change_row(&self, change: &FileChange, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let path = change.path.clone();
        let selected = self.git.selected.as_ref() == Some(&path);
        let (folder, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
        let (letter, color) = match change.describe() {
            "untracked" => ("U", theme.success),
            "added" => ("A", theme.success),
            "deleted" => ("D", theme.danger),
            "renamed" => ("R", theme.info),
            _ => ("M", theme.warning),
        };
        let click_path = path.clone();
        let line = div()
            .id(SharedString::from(format!("change-{path}")))
            .h_flex()
            .gap_2()
            .pl_6()
            .pr_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .when(selected, |el| el.bg(theme.muted))
            .hover(|style| style.bg(theme.muted))
            .child(div().text_sm().child(file.to_string()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(folder.to_string()),
            )
            .when(change.staged(), |el| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("staged"),
                )
            })
            .child(div().w(px(14.)).text_sm().text_color(color).child(letter))
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.select_git_change(&click_path);
                cx.notify();
            }));
        let mut row = div().v_flex().child(line);
        if selected {
            row = row.child(self.change_actions(change, cx)).child(
                div()
                    .id("git-diff")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .ml_6()
                    .p_2()
                    .rounded_md()
                    .bg(theme.background)
                    .font_family("monospace")
                    .text_xs()
                    .child(self.git.diff.clone()),
            );
        }
        row
    }

    fn change_actions(&self, change: &FileChange, cx: &mut Context<Self>) -> Div {
        let path = change.path.clone();
        let staged = change.staged();
        let stage_label = if staged { "Unstage" } else { "+ Stage" };
        let stage_path = path.clone();
        let mut actions = div().h_flex().gap_1().pl_6().py_1().child(self.git_button(
            "git-stage",
            stage_label,
            false,
            cx,
            move |studio, _, _| {
                let root = studio.workspace.root.clone();
                let result = if staged {
                    git::unstage(&root, &stage_path)
                } else {
                    git::stage(&root, &stage_path)
                };
                studio.git_result(result.map(|()| String::new()));
                studio.git.message = None;
            },
        ));
        if self.git.confirm_discard.as_ref() == Some(&path) {
            let discard = change.clone();
            actions =
                actions
                    .child(div().text_sm().text_color(cx.theme().danger).child(
                        if change.untracked() {
                            "Delete this new file?"
                        } else {
                            "Throw away these changes?"
                        },
                    ))
                    .child(
                        self.git_button(
                            "git-discard-yes",
                            "Yes, discard",
                            false,
                            cx,
                            move |studio, _, _| {
                                studio.git.confirm_discard = None;
                                let root = studio.workspace.root.clone();
                                let path = discard.path.clone();
                                studio.git_result(
                                    git::discard(&root, &discard)
                                        .map(|()| format!("Discarded the changes to {path}.")),
                                );
                            },
                        )
                        .danger(),
                    )
                    .child(
                        self.git_button("git-discard-no", "Keep", false, cx, |studio, _, _| {
                            studio.git.confirm_discard = None
                        }),
                    );
        } else {
            actions = actions.child(self.git_button(
                "git-discard",
                "↺ Discard",
                false,
                cx,
                move |studio, _, _| {
                    studio.git.confirm_discard = Some(path.clone());
                },
            ));
        }
        actions
    }

    fn select_git_change(&mut self, path: &str) {
        self.git.confirm_discard = None;
        if self.git.selected.as_deref() == Some(path) {
            self.git.selected = None;
            self.git.diff.clear();
            return;
        }
        let change = self
            .git
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.status.changes.iter().find(|c| c.path == path));
        let Some(change) = change else {
            return;
        };
        self.git.diff =
            git::diff(&self.workspace.root, change).unwrap_or_else(|err| err.to_string());
        self.git.selected = Some(path.to_string());
    }

    /// Commit what is staged, or everything when nothing is (as VS Code does); then sync.
    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>, sync: bool) {
        let message = self.git.commit_message.read(cx).value().trim().to_string();
        if message.is_empty() {
            self.git.message = Some(("Write a commit message first.".to_string(), true));
            return;
        }
        let root = self.workspace.root.clone();
        let staged = self
            .git
            .snapshot
            .as_ref()
            .is_some_and(|s| s.status.changes.iter().any(FileChange::staged));
        let committed = if staged {
            git::commit(&root, &message)
        } else {
            git::commit_everything(&root, &message)
        };
        let hash = match committed {
            Ok(hash) => hash,
            Err(err) => return self.git_result(Err(err)),
        };
        self.git
            .commit_message
            .update(cx, |input, cx| input.set_value("", window, cx));
        let logged = rlab_core::project::decisions::by_researcher(
            &root,
            None,
            &format!("Committed {hash}: {message}"),
        );
        let note = match logged {
            Ok(()) => format!("Committed {hash}."),
            Err(err) => {
                format!("Committed {hash}, but the decision log could not be written: {err}")
            }
        };
        self.git_result(Ok(note));
        if sync {
            self.git_background(cx, |root| {
                git::sync(&root).map(|_| "Committed and synced.".to_string())
            });
        }
    }

    /// Hand the commit to the project lead, which reads the diff and writes the messages.
    fn ask_lead_to_commit(&mut self) {
        let running = self
            .workspace
            .agents
            .live
            .get(LEAD_ID)
            .is_some_and(|live| live.running());
        let command = if running {
            AgentCommand::Send(LEAD_COMMIT_REQUEST.to_string())
        } else {
            AgentCommand::StartWith(LEAD_COMMIT_REQUEST.to_string())
        };
        self.workspace.command(LEAD_ID, command);
        self.panels.chat = false;
        self.git.message = Some((
            "Asked the lead to write the commit; follow it in the project chat.".to_string(),
            false,
        ));
    }
}

fn group_header(title: &str, count: usize, hint: Option<&str>, open: bool, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .h_flex()
        .gap_2()
        .items_center()
        .py_1()
        .child(
            div()
                .w(px(12.))
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(if open { "▾" } else { "▸" }),
        )
        .child(div().font_semibold().text_sm().child(title.to_string()))
        .child(
            div()
                .px_2()
                .rounded_full()
                .bg(theme.muted)
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(count.to_string()),
        )
        .children(hint.map(|hint| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(hint.to_string())
        }))
}
