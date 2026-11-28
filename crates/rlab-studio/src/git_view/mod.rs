//! The Git tab, laid out like VS Code's Source Control: the repository and a Sync button
//! (or Publish / Connect when the project is not on GitHub yet), the commit box, the
//! changes (the researcher's work apart from rlab's own records), automatic commits, the
//! GitHub account and recent commits.

mod account;
mod changes;
mod history;
mod publish;
mod repository;

use std::path::{Path, PathBuf};

use gpui_kit::component::button::*;
use gpui_kit::component::input::InputState;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::git::github::{Account, RemoteRepo};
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
    /// `None` until the project has been looked at; never checked while drawing.
    is_repo: Option<bool>,
    snapshot: Option<Snapshot>,
    selected: Option<String>,
    diff: String,
    /// The outcome of the last action, and whether it failed.
    message: Option<(String, bool)>,
    /// A network action (sync, publish, sign-in) is running.
    busy: bool,
    commit_message: Entity<InputState>,
    remote_url: Entity<InputState>,
    repo_name: Entity<InputState>,
    menu_open: bool,
    changing_remote: bool,
    publish_open: bool,
    publish_public: bool,
    connect_open: bool,
    repos: Option<Result<Vec<RemoteRepo>, String>>,
    records_open: bool,
    /// A file whose changes the researcher asked to discard, waiting for "Yes".
    confirm_discard: Option<String>,
    /// `None` while it is being read.
    account: Option<Result<Account, String>>,
    account_loading: bool,
    sign_in_code: Option<String>,
}

impl GitPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Studio>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        GitPanel {
            is_repo: None,
            snapshot: None,
            selected: None,
            diff: String::new(),
            message: None,
            busy: false,
            commit_message: input("Message (Ctrl+Enter to commit)", window, cx),
            remote_url: input(
                "…or paste a URL: git@github.com:you/project.git",
                window,
                cx,
            ),
            repo_name: input("Repository name", window, cx),
            menu_open: false,
            changing_remote: false,
            publish_open: false,
            publish_public: false,
            connect_open: false,
            repos: None,
            records_open: false,
            confirm_discard: None,
            account: None,
            account_loading: false,
            sign_in_code: None,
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
        let is_repo = git::is_repo(&root);
        self.git.is_repo = Some(is_repo);
        if !is_repo {
            self.git.snapshot = None;
            return;
        }
        match read_snapshot(&root) {
            Ok(snapshot) => {
                let still_there =
                    |path: &String| snapshot.status.changes.iter().any(|c| &c.path == path);
                if !self.git.selected.as_ref().is_some_and(still_there) {
                    self.git.selected = None;
                    self.git.diff.clear();
                }
                self.git.snapshot = Some(snapshot);
            }
            Err(err) => self.git.message = Some((err.to_string(), true)),
        }
    }

    pub fn git_tab(&mut self, cx: &mut Context<Self>) -> Div {
        if self.git.is_repo.is_none() {
            self.refresh_git();
        }
        if self.git.account.is_none() {
            self.refresh_account(cx);
        }
        if self.git.is_repo == Some(false) {
            return self.not_a_repository(cx);
        }
        let Some(snapshot) = self.git.snapshot.as_ref() else {
            return div().child("Reading the repository…");
        };
        let mut tab = div().v_flex().gap_3();
        tab = match &snapshot.remote {
            Some(remote) => tab.child(self.repository_card(snapshot, remote, cx)),
            None => tab.child(self.publish_card(snapshot, cx)),
        };
        if let Some(message) = self.git_message(cx) {
            tab = tab.child(message);
        }
        tab.child(self.commit_card(snapshot, cx))
            .child(self.changes_card(snapshot, cx))
            .child(self.automation_card(snapshot, cx))
            .child(self.account_card(cx))
            .child(history::recent_commits(&snapshot.log, cx))
    }

    fn not_a_repository(&self, cx: &mut Context<Self>) -> Div {
        div()
            .v_flex()
            .gap_2()
            .child("This project is not in a git repository yet.")
            .child(self.git_button(
                "git-init",
                "Start tracking it with git",
                false,
                cx,
                |studio, _, _| {
                    let root = studio.workspace.root.clone();
                    studio.git_result(
                        git::init_if_needed(&root).map(|_| "Started a git repository.".to_string()),
                    );
                },
            ))
    }

    fn git_message(&self, cx: &App) -> Option<Div> {
        let (text, error) = self.git.message.as_ref()?;
        let theme = cx.theme();
        let color = if *error { theme.danger } else { theme.success };
        Some(div().text_sm().text_color(color).child(text.clone()))
    }

    /// Show the outcome of a quick action and read the repository again.
    fn git_result(&mut self, result: rlab_core::Result<String>) {
        self.git.message = Some(match result {
            Ok(text) => (text, false),
            Err(err) => (err.to_string(), true),
        });
        self.refresh_git();
    }

    /// Run a network action without freezing the window.
    fn git_background(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(PathBuf) -> rlab_core::Result<String> + Send + 'static,
    ) {
        if self.git.busy {
            return;
        }
        self.git.busy = true;
        self.git.menu_open = false;
        self.git.message = Some(("Working…".to_string(), false));
        let root = self.workspace.root.clone();
        let work = cx.background_executor().spawn(async move { action(root) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            // The window may have closed meanwhile; then there is nothing to update.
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
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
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

/// A rounded section of the tab.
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
