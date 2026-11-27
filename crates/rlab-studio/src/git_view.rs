//! The Git tab: which repository the project belongs to, its changes and their diffs,
//! committing and pushing, recent commits, and the automatic commit settings.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::git::{self, Commit, Status};
use rlab_core::project::settings::{self, GitSettings};

use crate::Studio;

/// What the tab shows, read from git when the tab opens and after every action.
#[derive(Default)]
struct Snapshot {
    status: Status,
    remote: Option<String>,
    log: Vec<Commit>,
    settings: GitSettings,
}

pub struct GitPanel {
    snapshot: Option<Snapshot>,
    selected: Option<String>,
    diff: String,
    /// Shown under the header: the outcome of the last action.
    message: Option<(String, bool)>,
    /// A push, pull or repository creation is running.
    busy: bool,
    commit_message: Entity<InputState>,
    remote_url: Entity<InputState>,
    repo_name: Entity<InputState>,
}

impl GitPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        GitPanel {
            snapshot: None,
            selected: None,
            diff: String::new(),
            message: None,
            busy: false,
            commit_message: cx.new(|cx| InputState::new(window, cx).placeholder("Commit message")),
            remote_url: cx.new(|cx| {
                InputState::new(window, cx).placeholder("git@github.com:you/project.git")
            }),
            repo_name: cx.new(|cx| InputState::new(window, cx).placeholder("Repository name")),
        }
    }
}

fn read_snapshot(root: &Path) -> rlab_core::Result<Snapshot> {
    Ok(Snapshot {
        status: git::status(root)?,
        remote: git::remote_url(root)?,
        log: git::log(root, 8)?,
        settings: settings::load_git(root)?,
    })
}

impl Studio {
    /// Read the repository again (after opening the tab or any change).
    pub fn refresh_git(&mut self) {
        let root = self.workspace.root.clone();
        match read_snapshot(&root) {
            Ok(snapshot) => {
                if let Some(selected) = &self.git.selected
                    && !snapshot
                        .status
                        .changes
                        .iter()
                        .any(|change| &change.path == selected)
                {
                    self.git.selected = None;
                    self.git.diff.clear();
                }
                self.git.snapshot = Some(snapshot);
            }
            Err(err) => self.git.message = Some((err.to_string(), true)),
        }
    }

    pub fn git_tab(&mut self, cx: &mut Context<Self>) -> Div {
        if !git::is_repo(&self.workspace.root) {
            return div().child("This project is not a git repository.");
        }
        if self.git.snapshot.is_none() {
            self.refresh_git();
        }
        let Some(snapshot) = &self.git.snapshot else {
            return div().child("Reading the repository…");
        };
        let mut tab = div()
            .v_flex()
            .gap_4()
            .child(self.git_header(snapshot, cx))
            .child(self.git_remote(snapshot, cx));
        if let Some((text, error)) = &self.git.message {
            let theme = cx.theme();
            tab = tab.child(
                div()
                    .text_sm()
                    .text_color(if *error { theme.danger } else { theme.success })
                    .child(text.clone()),
            );
        }
        tab.child(self.git_changes(snapshot, cx))
            .child(self.git_commit_box(snapshot, cx))
            .child(self.git_automatic(snapshot, cx))
            .child(git_log(&snapshot.log, cx))
    }

    fn git_header(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let status = &snapshot.status;
        let tracking = match &status.upstream {
            Some(upstream) => format!(
                "{} → {upstream} · {} to push · {} to pull",
                status.branch, status.ahead, status.behind
            ),
            None => format!("{} · not pushed yet", status.branch),
        };
        div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(div().flex_1().text_lg().child(tracking))
            .child(
                self.git_button("git-refresh", "Refresh", false, cx, |studio, _, _| {
                    studio.refresh_git();
                }),
            )
    }

    fn git_remote(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let mut section = div().v_flex().gap_2();
        section = match &snapshot.remote {
            Some(url) => section.child(div().text_sm().child(format!("Remote repository: {url}"))),
            None => section.child(div().text_sm().text_color(cx.theme().warning).child(
                "Not connected to a remote repository. Connect one, or create it on GitHub.",
            )),
        };
        section
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.git.remote_url)))
                    .child(self.git_button(
                        "git-connect",
                        if snapshot.remote.is_some() {
                            "Change remote"
                        } else {
                            "Connect"
                        },
                        false,
                        cx,
                        |studio, _, cx| {
                            let url = studio.git.remote_url.read(cx).value().to_string();
                            let root = studio.workspace.root.clone();
                            studio.git_result(
                                git::set_remote(&root, &url).map(|()| "Remote saved.".to_string()),
                            );
                        },
                    )),
            )
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.git.repo_name)))
                    .child(self.git_button(
                        "git-create",
                        "Create private GitHub repo",
                        snapshot.remote.is_some(),
                        cx,
                        |studio, _, cx| {
                            let name = studio.git.repo_name.read(cx).value().to_string();
                            studio.git_background(cx, move |root| {
                                git::create_github_repo(&root, &name, false)
                                    .map(|url| format!("Created and pushed: {url}"))
                            });
                        },
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("Creating a repository uses the GitHub CLI (gh) signed in as you."),
            )
    }

    fn git_changes(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let changes = &snapshot.status.changes;
        let mut list = div().v_flex().gap_1().child(
            div()
                .text_lg()
                .child(format!("Changes ({})", changes.len())),
        );
        if changes.is_empty() {
            return list.child(div().text_sm().child("Nothing to commit."));
        }
        let theme = cx.theme();
        for change in changes {
            let path = change.path.clone();
            let selected = self.git.selected.as_ref() == Some(&path);
            list = list.child(
                div()
                    .id(SharedString::from(format!("change-{path}")))
                    .h_flex()
                    .gap_3()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(if selected {
                        theme.accent
                    } else {
                        theme.transparent
                    })
                    .hover(|style| style.bg(theme.muted))
                    .child(
                        div()
                            .w(px(76.))
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(change.describe()),
                    )
                    .child(div().text_sm().truncate().child(path.clone()))
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.select_git_change(&path);
                        cx.notify();
                    })),
            );
        }
        if self.git.selected.is_some() {
            list = list.child(
                div()
                    .id("git-diff")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .p_2()
                    .rounded_md()
                    .bg(theme.secondary)
                    .font_family("monospace")
                    .text_xs()
                    .child(self.git.diff.clone()),
            );
        }
        list
    }

    fn select_git_change(&mut self, path: &str) {
        if self.git.selected.as_deref() == Some(path) {
            self.git.selected = None;
            self.git.diff.clear();
            return;
        }
        let Some(change) = self
            .git
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.status.changes.iter().find(|c| c.path == path))
        else {
            return;
        };
        self.git.diff =
            git::diff(&self.workspace.root, change).unwrap_or_else(|err| err.to_string());
        self.git.selected = Some(path.to_string());
    }

    fn git_commit_box(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let nothing = snapshot.status.changes.is_empty();
        let no_remote = snapshot.remote.is_none();
        div()
            .v_flex()
            .gap_2()
            .child(Input::new(&self.git.commit_message))
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(self.git_button(
                        "git-commit",
                        "Commit all",
                        nothing,
                        cx,
                        |studio, window, cx| {
                            studio.commit_all(window, cx, false);
                        },
                    ))
                    .child(self.git_button(
                        "git-commit-push",
                        "Commit & Push",
                        nothing || no_remote,
                        cx,
                        |studio, window, cx| studio.commit_all(window, cx, true),
                    ))
                    .child(
                        self.git_button("git-push", "Push", no_remote, cx, |studio, _, cx| {
                            studio.git_background(cx, |root| {
                                git::push(&root).map(|_| "Pushed.".to_string())
                            });
                        }),
                    )
                    .child(
                        self.git_button("git-pull", "Pull", no_remote, cx, |studio, _, cx| {
                            studio.git_background(cx, |root| {
                                git::pull(&root).map(|_| "Pulled.".to_string())
                            });
                        }),
                    ),
            )
    }

    fn commit_all(&mut self, window: &mut Window, cx: &mut Context<Self>, push: bool) {
        let message = self.git.commit_message.read(cx).value().trim().to_string();
        if message.is_empty() {
            self.git.message = Some(("Write a commit message first.".to_string(), true));
            return;
        }
        let root = self.workspace.root.clone();
        match git::commit_everything(&root, &message) {
            Ok(hash) => {
                let _ = rlab_core::project::decisions::by_researcher(
                    &root,
                    None,
                    &format!("Committed {hash}: {message}"),
                );
                self.git.message = Some((format!("Committed {hash}."), false));
                self.git
                    .commit_message
                    .update(cx, |input, cx| input.set_value("", window, cx));
                if push {
                    self.git_background(cx, |root| {
                        git::push(&root).map(|_| "Committed and pushed.".to_string())
                    });
                }
            }
            Err(err) => self.git.message = Some((err.to_string(), true)),
        }
        self.refresh_git();
    }

    fn git_automatic(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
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
        let toggle_commit = current.clone();
        let toggle_push = current;
        div()
            .v_flex()
            .gap_1()
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(self.git_button("git-auto-commit", commit_label, false, cx, move |studio, _, _| {
                        let mut next = toggle_commit.clone();
                        next.auto_commit = !next.auto_commit;
                        studio.save_git_settings(&next);
                    }))
                    .child(self.git_button("git-auto-push", push_label, false, cx, move |studio, _, _| {
                        let mut next = toggle_push.clone();
                        next.auto_push = !next.auto_push;
                        studio.save_git_settings(&next);
                    })),
            )
            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(
                "Auto-commit saves each substep's own files when it passes its check; auto-push sends them to the remote.",
            ))
    }

    fn save_git_settings(&mut self, next: &GitSettings) {
        let root = self.workspace.root.clone();
        self.git_result(
            settings::save_git(&root, next).map(|()| "Git settings saved.".to_string()),
        );
    }

    /// Show the outcome of a quick action and read the repository again.
    fn git_result(&mut self, result: rlab_core::Result<String>) {
        self.git.message = Some(match result {
            Ok(text) => (text, false),
            Err(err) => (err.to_string(), true),
        });
        self.refresh_git();
    }

    /// Run a network action (push, pull, create) without freezing the window.
    fn git_background(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(PathBuf) -> rlab_core::Result<String> + Send + 'static,
    ) {
        if self.git.busy {
            return;
        }
        self.git.busy = true;
        self.git.message = Some(("Working…".to_string(), false));
        let root = self.workspace.root.clone();
        let work = cx.background_executor().spawn(async move { action(root) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |studio, cx| {
                studio.git.busy = false;
                studio.git_result(result);
                cx.notify();
            });
        })
        .detach();
    }

    fn git_button(
        &self,
        id: &'static str,
        label: &'static str,
        disabled: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
    ) -> Button {
        Button::new(id)
            .label(label)
            .disabled(disabled || self.git.busy)
            .on_click(cx.listener(move |studio, _, window, cx| {
                action(studio, window, cx);
                cx.notify();
            }))
    }
}

fn git_log(log: &[Commit], cx: &App) -> Div {
    let mut list = div()
        .v_flex()
        .gap_1()
        .child(div().text_lg().child("Recent commits"));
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
                        .child(commit.hash.clone()),
                )
                .child(div().flex_1().truncate().child(commit.subject.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(commit.when.clone()),
                ),
        );
    }
    list
}
