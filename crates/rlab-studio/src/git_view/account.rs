//! The GitHub account behind publishing, pushing and pulling: who is signed in through
//! the GitHub CLI, signing in with the browser (a one-time code), switching and signing
//! out. Every call to `gh` runs in the background.

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::git::github::{self, Account};

use super::card;
use crate::Studio;

impl Studio {
    /// Read who is signed in, without blocking the window.
    pub(super) fn refresh_account(&mut self, cx: &mut Context<Self>) {
        if self.git.account_loading {
            return;
        }
        self.git.account_loading = true;
        let work = cx
            .background_executor()
            .spawn(async move { github::account() });
        cx.spawn(async move |this, cx| {
            let account = work.await.map_err(|err| err.to_string());
            // The window may have closed meanwhile; then there is nothing to update.
            let _ = this.update(cx, |studio, cx| {
                studio.git.account_loading = false;
                studio.git.account = Some(account);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn account_card(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let (initial, title, detail, actions) = match &self.git.account {
            None => ("·".to_string(), "Checking GitHub…".to_string(), String::new(), Vec::new()),
            Some(Err(err)) => ("!".to_string(), "Could not check the GitHub sign-in".to_string(), err.clone(), Vec::new()),
            Some(Ok(Account::NoCli)) => (
                "?".to_string(),
                "The GitHub CLI (gh) is not installed".to_string(),
                "Install gh to publish, push and pull with your GitHub account.".to_string(),
                Vec::new(),
            ),
            Some(Ok(Account::SignedOut)) => (
                "?".to_string(),
                "Not signed in to GitHub".to_string(),
                "Sign in to publish, push and pull. rlab uses the GitHub CLI (gh); your token stays in its keyring.".to_string(),
                vec![self.sign_in_button("Sign in with browser", cx).primary()],
            ),
            Some(Ok(Account::SignedIn { login })) => {
                let out = login.clone();
                (
                    login.chars().next().map_or("?".to_string(), |c| c.to_uppercase().to_string()),
                    login.clone(),
                    "GitHub · signed in with the GitHub CLI (gh)".to_string(),
                    vec![
                        self.sign_in_button("Switch account", cx),
                        self.git_button("git-sign-out", "Sign out", false, cx, move |studio, _, cx| studio.sign_out(&out, cx)).ghost(),
                    ],
                )
            }
        };
        let row = div()
            .h_flex()
            .gap_3()
            .items_center()
            .child(
                div()
                    .size(px(30.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme.primary.opacity(0.3))
                    .child(initial),
            )
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_semibold().child(title))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(detail),
                    ),
            )
            .children(actions);
        let mut section = card(cx).child(row);
        if let Some(code) = &self.git.sign_in_code {
            section = section.child(self.sign_in_code_row(code, cx));
        }
        section
    }

    fn sign_in_button(&self, label: &'static str, cx: &mut Context<Self>) -> Button {
        self.git_button(
            SharedString::from(format!("git-{label}")),
            label,
            false,
            cx,
            |studio, _, cx| studio.sign_in(cx),
        )
    }

    fn sign_in_code_row(&self, code: &str, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let copied = code.to_string();
        div()
            .h_flex()
            .gap_3()
            .items_center()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(theme.info.opacity(0.45))
            .bg(theme.info.opacity(0.1))
            .child(
                div()
                    .text_sm()
                    .child("Enter this code on the GitHub page that just opened:"),
            )
            .child(
                div()
                    .text_lg()
                    .font_semibold()
                    .text_color(theme.info)
                    .child(code.to_string()),
            )
            .child(div().flex_1())
            .child(
                Button::new("git-copy-code")
                    .ghost()
                    .small()
                    .label("Copy code")
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("Waiting for GitHub…"),
            )
    }

    /// Start the browser sign-in: show the code, open GitHub's page, then wait for the
    /// researcher to approve it there.
    fn sign_in(&mut self, cx: &mut Context<Self>) {
        self.git.busy = true;
        self.git.message = None;
        let start = cx
            .background_executor()
            .spawn(async move { github::start_sign_in() });
        cx.spawn(async move |this, cx| {
            let sign_in = match start.await {
                Ok(sign_in) => sign_in,
                Err(err) => {
                    // The window may have closed meanwhile; then there is nothing to update.
                    let _ = this.update(cx, |studio, cx| {
                        studio.finish_sign_in(Err(err.to_string()), cx)
                    });
                    return;
                }
            };
            let code = sign_in.code.clone();
            let _ = this.update(cx, |studio, cx| {
                studio.git.sign_in_code = Some(code);
                cx.open_url(github::DEVICE_URL);
                cx.notify();
            });
            let done = cx
                .background_executor()
                .spawn(async move { github::finish(sign_in) })
                .await;
            let _ = this.update(cx, |studio, cx| {
                studio.finish_sign_in(done.map_err(|err| err.to_string()), cx)
            });
        })
        .detach();
    }

    fn finish_sign_in(&mut self, account: Result<Account, String>, cx: &mut Context<Self>) {
        self.git.busy = false;
        self.git.sign_in_code = None;
        self.git.message = Some(match &account {
            Ok(Account::SignedIn { login }) => (format!("Signed in to GitHub as {login}."), false),
            Ok(_) => ("GitHub sign-in did not complete.".to_string(), true),
            Err(err) => (err.clone(), true),
        });
        self.git.account = Some(account);
        cx.notify();
    }

    fn sign_out(&mut self, login: &str, cx: &mut Context<Self>) {
        let login = login.to_string();
        self.git_background(cx, move |_| {
            github::sign_out(&login).map(|()| format!("Signed out of GitHub ({login})."))
        });
        self.git.account = None;
    }
}
