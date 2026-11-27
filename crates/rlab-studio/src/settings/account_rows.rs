//! The Accounts & sign-in rows of the Agent tab: one per backend, with its status and
//! log in, log out and refresh.

use gpui_kit::{
    component::{button::*, *},
    *,
};
use rlab_core::types::AgentBackend;

use super::SettingsPanel;
use crate::Studio;
use crate::accounts::{self, AccountStatus};

/// The name shown on an account row.
fn account_label(backend: AgentBackend) -> &'static str {
    match backend {
        AgentBackend::Claude => "Claude Code",
        AgentBackend::Codex | AgentBackend::Agy => backend.label(),
    }
}

impl SettingsPanel {
    pub(super) fn accounts_section(&self, cx: &mut Context<Studio>) -> Div {
        let mut rows = div().v_flex().gap_2();
        for backend in AgentBackend::ALL {
            rows = rows.child(self.account_row(backend, cx));
        }
        rows
    }

    fn account_status(&self, backend: AgentBackend) -> &AccountStatus {
        match backend {
            AgentBackend::Claude => &self.accounts.claude,
            AgentBackend::Codex => &self.accounts.codex,
            AgentBackend::Agy => &self.accounts.agy,
        }
    }

    fn account_row(&self, backend: AgentBackend, cx: &mut Context<Studio>) -> Div {
        let theme = cx.theme();
        let (border, secondary) = (theme.border, theme.secondary);
        div()
            .h_flex()
            .items_center()
            .gap_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(border)
            .bg(secondary)
            .child(self.account_info(backend, cx))
            .child(self.account_actions(backend, cx))
    }

    fn account_info(&self, backend: AgentBackend, cx: &mut Context<Studio>) -> Div {
        let theme = cx.theme();
        let status = self.account_status(backend);
        let dot_color = match status {
            AccountStatus::SignedIn { .. } => theme.success,
            AccountStatus::SignedOut => theme.warning,
            AccountStatus::Unavailable(_) => theme.danger,
        };
        let headline = div()
            .h_flex()
            .gap_2()
            .items_center()
            .child(div().size(px(8.)).rounded_full().bg(dot_color))
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .child(account_label(backend)),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.foreground)
                    .truncate()
                    .child(status.headline()),
            );
        let mut info = div().v_flex().flex_1().min_w_0().gap_0p5().child(headline);
        if let Some(detail) = status.subline() {
            info = info.child(
                div()
                    .pl_4()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(detail.to_string()),
            );
        }
        info
    }

    fn account_actions(&self, backend: AgentBackend, cx: &mut Context<Studio>) -> Div {
        let key = backend.as_str();
        let mut actions = div().h_flex().gap_2().items_center();
        // AGY signs in through its own CLI; rlab only reads its status.
        if backend != AgentBackend::Agy {
            let auth = if self.account_status(backend).is_signed_in() {
                Button::new(SharedString::from(format!("{key}-auth-logout")))
                    .small()
                    .label("Log out")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.settings.logout_account(backend, cx);
                    }))
            } else {
                Button::new(SharedString::from(format!("{key}-auth-login")))
                    .small()
                    .primary()
                    .label("Log in")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        studio.settings.login_account(backend, cx);
                    }))
            };
            actions = actions.child(auth);
        }
        actions.child(
            Button::new(SharedString::from(format!("{key}-auth-refresh")))
                .small()
                .ghost()
                .label("Refresh")
                .on_click(cx.listener(move |studio, _, _, cx| {
                    studio.settings.refresh_account(backend, cx);
                })),
        )
    }

    fn login_account(&mut self, backend: AgentBackend, cx: &mut Context<Studio>) {
        let result = match backend {
            AgentBackend::Claude => accounts::start_claude_login(),
            AgentBackend::Codex => accounts::start_codex_login(),
            AgentBackend::Agy => return,
        };
        self.message = Some(match result {
            Ok(msg) => (msg, false),
            Err(err) => (err, true),
        });
        cx.notify();
    }

    fn logout_account(&mut self, backend: AgentBackend, cx: &mut Context<Studio>) {
        let result = match backend {
            AgentBackend::Claude => accounts::logout_claude(),
            AgentBackend::Codex => accounts::logout_codex(),
            AgentBackend::Agy => return,
        };
        if result.is_ok() {
            match backend {
                AgentBackend::Claude => self.accounts.claude = AccountStatus::SignedOut,
                AgentBackend::Codex => self.accounts.codex = AccountStatus::SignedOut,
                AgentBackend::Agy => {}
            }
        }
        self.message = Some(match result {
            Ok(msg) => (msg, false),
            Err(err) => (err, true),
        });
        cx.notify();
    }

    fn refresh_account(&mut self, backend: AgentBackend, cx: &mut Context<Studio>) {
        match backend {
            AgentBackend::Claude => self.accounts.claude = accounts::read_claude_account(),
            AgentBackend::Codex => self.accounts.codex = accounts::read_codex_account(),
            AgentBackend::Agy => self.accounts.agy = accounts::read_agy_account(),
        }
        self.message = Some(match self.account_status(backend) {
            AccountStatus::Unavailable(err) => (err.clone(), true),
            _ => (
                format!("Refreshed {} account status.", backend.as_str()),
                false,
            ),
        });
        cx.notify();
    }
}
