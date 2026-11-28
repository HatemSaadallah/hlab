//! A project that is not on GitHub yet: publish it as a new repository (private or
//! public), or connect a repository the researcher already has.

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::git::{self, github};

use super::repository::branch_chip;
use super::{Snapshot, card};
use crate::Studio;

/// Repositories offered when connecting an existing one.
const REPOS_LISTED: usize = 30;

impl Studio {
    pub(super) fn publish_card(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let header = div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(div().size(px(9.)).rounded_full().bg(theme.muted_foreground))
            .child(
                div()
                    .font_semibold()
                    .child("This project is only on this computer"),
            )
            .child(div().flex_1())
            .child(branch_chip(&snapshot.status.branch, cx));
        let choices = div()
            .h_flex()
            .gap_2()
            .child(
                self.git_button(
                    "git-publish-open",
                    "⇪  Publish to GitHub",
                    false,
                    cx,
                    |studio, window, cx| {
                        studio.git.publish_open = !studio.git.publish_open;
                        studio.git.connect_open = false;
                        let name = rlab_app::projects::folder_name(&studio.workspace.root);
                        studio
                            .git
                            .repo_name
                            .update(cx, |input, cx| input.set_value(name, window, cx));
                    },
                )
                .primary(),
            )
            .child(self.git_button(
                "git-connect-open",
                "Connect an existing repository…",
                false,
                cx,
                |studio, _, cx| {
                    studio.git.connect_open = !studio.git.connect_open;
                    studio.git.publish_open = false;
                    if studio.git.connect_open && studio.git.repos.is_none() {
                        studio.load_repositories(cx);
                    }
                },
            ));
        let mut section = card(cx)
            .child(header)
            .child(div().text_sm().text_color(theme.muted_foreground).child(
                "Publish it to GitHub to back it up and share it, or connect a repository you already have.",
            ))
            .child(choices);
        if self.git.publish_open {
            section = section.child(self.publish_form(cx));
        }
        if self.git.connect_open {
            section = section.child(self.connect_form(cx));
        }
        section
    }

    fn publish_form(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let login = match &self.git.account {
            Some(Ok(github::Account::SignedIn { login })) => Some(login.clone()),
            _ => None,
        };
        let public = self.git.publish_public;
        let visibility = |label: &'static str, wants_public: bool, cx: &mut Context<Self>| {
            let button = self.git_button(
                SharedString::from(format!("git-visibility-{label}")),
                label,
                false,
                cx,
                move |studio, _, _| {
                    studio.git.publish_public = wants_public;
                },
            );
            if public == wants_public {
                button.primary()
            } else {
                button
            }
        };
        let row = div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "{} /",
                        login.clone().unwrap_or_else(|| "you".to_string())
                    )),
            )
            .child(div().flex_1().child(Input::new(&self.git.repo_name)))
            .child(visibility("Private", false, cx))
            .child(visibility("Public", true, cx))
            .child(
                self.git_button(
                    "git-publish",
                    "Publish",
                    login.is_none(),
                    cx,
                    move |studio, _, cx| {
                        let name = studio.git.repo_name.read(cx).value().trim().to_string();
                        studio.git.publish_open = false;
                        studio.git_background(cx, move |root| {
                            git::create_github_repo(&root, &name, public)
                                .map(|url| format!("Published to {url}"))
                        });
                    },
                )
                .primary(),
            );
        let hint = if login.is_some() {
            "Creates the repository on your account, makes it this project's remote, and pushes the branch."
        } else {
            "Sign in to GitHub below first."
        };
        div()
            .v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .bg(theme.muted)
            .child(row)
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint),
            )
    }

    fn connect_form(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let mut list = div().v_flex().gap_0p5();
        match &self.git.repos {
            None => {
                list = list.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Listing your repositories…"),
                )
            }
            Some(Err(err)) => {
                list = list.child(div().text_sm().text_color(theme.danger).child(err.clone()))
            }
            Some(Ok(repos)) => {
                for (index, repo) in repos.iter().enumerate() {
                    list = list.child(self.repo_row(index, repo, cx));
                }
            }
        }
        let url_row = div()
            .h_flex()
            .gap_2()
            .child(div().flex_1().child(Input::new(&self.git.remote_url)))
            .child(
                self.git_button("git-connect-url", "Connect", false, cx, |studio, _, cx| {
                    let url = studio.git.remote_url.read(cx).value().trim().to_string();
                    studio.connect_remote(&url);
                })
                .primary(),
            );
        div()
            .v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .bg(theme.muted)
            .child(list)
            .child(url_row)
            .child(div().text_xs().text_color(theme.muted_foreground).child(
                "Your repositories are listed from your GitHub account; any git URL works too.",
            ))
    }

    fn repo_row(
        &self,
        index: usize,
        repo: &github::RemoteRepo,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let url = format!("{}.git", repo.url);
        div()
            .id(SharedString::from(format!("git-repo-{index}")))
            .h_flex()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|style| style.bg(theme.accent))
            .child(div().text_sm().child(repo.name_with_owner.clone()))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(if repo.is_private { "private" } else { "public" }),
            )
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.connect_remote(&url);
                cx.notify();
            }))
    }

    fn connect_remote(&mut self, url: &str) {
        let root = self.workspace.root.clone();
        self.git.connect_open = false;
        self.git_result(
            git::set_remote(&root, url)
                .map(|()| format!("Connected to {url}. Sync to push your commits.")),
        );
    }

    fn load_repositories(&mut self, cx: &mut Context<Self>) {
        let work = cx
            .background_executor()
            .spawn(async move { github::repositories(REPOS_LISTED) });
        cx.spawn(async move |this, cx| {
            let repos = work.await.map_err(|err| err.to_string());
            // The window may have closed meanwhile; then there is nothing to update.
            let _ = this.update(cx, |studio, cx| {
                studio.git.repos = Some(repos);
                cx.notify();
            });
        })
        .detach();
    }
}
