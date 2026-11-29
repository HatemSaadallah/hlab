//! The Accounts & sign-in rows of the Agent tab. Reading an account runs its CLI, which
//! can take seconds, so every command here works on a blocking task.

use rlab_app::accounts::{self, AccountStatus};
use serde::Serialize;

use super::RunsOn;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum AccountState {
    SignedIn,
    SignedOut,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    pub backend: RunsOn,
    pub name: String,
    pub state: AccountState,
    /// The email, "Signed in", "Not signed in" or why it is unavailable.
    pub headline: String,
    /// Organisation, plan or version, when known.
    pub detail: Option<String>,
    /// AGY signs in through its own CLI; Assay only reads its status.
    pub can_sign_in: bool,
}

/// A row after an action, with what to tell the researcher.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountUpdate {
    pub row: AccountRow,
    pub message: String,
}

pub fn account_row(backend: RunsOn, status: &AccountStatus) -> AccountRow {
    let state = match status {
        AccountStatus::SignedIn { .. } => AccountState::SignedIn,
        AccountStatus::SignedOut => AccountState::SignedOut,
        AccountStatus::Unavailable(_) => AccountState::Unavailable,
    };
    AccountRow {
        backend,
        name: backend.program().to_string(),
        state,
        headline: status.headline(),
        detail: status.subline().map(str::to_string),
        can_sign_in: backend != RunsOn::Agy,
    }
}

fn read(backend: RunsOn) -> AccountStatus {
    match backend {
        RunsOn::Claude => accounts::read_claude_account(),
        RunsOn::Codex => accounts::read_codex_account(),
        RunsOn::Agy => accounts::read_agy_account(),
    }
}

/// What a refresh tells the researcher: the reason when the CLI could not be read.
pub fn refreshed_message(row: &AccountRow) -> String {
    match row.state {
        AccountState::Unavailable => row.headline.clone(),
        AccountState::SignedIn | AccountState::SignedOut => {
            format!("Refreshed the {} account.", row.name)
        }
    }
}

const BACKENDS: [RunsOn; 3] = [RunsOn::Claude, RunsOn::Codex, RunsOn::Agy];

/// Every backend's account, the three CLIs run side by side.
#[tauri::command]
#[specta::specta]
pub async fn settings_accounts() -> Result<Vec<AccountRow>, String> {
    super::blocking(|| {
        let rows = std::thread::scope(|scope| {
            let readers = BACKENDS.map(|backend| scope.spawn(move || read(backend)));
            BACKENDS
                .into_iter()
                .zip(readers)
                .map(|(backend, reader)| {
                    let status = reader.join().unwrap_or_else(|_| {
                        AccountStatus::Unavailable("The account check stopped.".into())
                    });
                    account_row(backend, &status)
                })
                .collect()
        });
        Ok(rows)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn settings_refresh_account(backend: RunsOn) -> Result<AccountUpdate, String> {
    super::blocking(move || {
        let row = account_row(backend, &read(backend));
        let message = refreshed_message(&row);
        Ok(AccountUpdate { row, message })
    })
    .await
}

/// Start the CLI's browser sign-in; the researcher refreshes when it is done.
#[tauri::command]
#[specta::specta]
pub async fn settings_log_in(backend: RunsOn) -> Result<String, String> {
    super::blocking(move || match backend {
        RunsOn::Claude => accounts::start_claude_login(),
        RunsOn::Codex => accounts::start_codex_login(),
        RunsOn::Agy => Err("AGY signs in through Antigravity CLI or the IDE.".into()),
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn settings_log_out(backend: RunsOn) -> Result<AccountUpdate, String> {
    super::blocking(move || {
        let message = match backend {
            RunsOn::Claude => accounts::logout_claude(),
            RunsOn::Codex => accounts::logout_codex(),
            RunsOn::Agy => Err("AGY signs out through Antigravity CLI or the IDE.".into()),
        }?;
        let row = account_row(backend, &AccountStatus::SignedOut);
        Ok(AccountUpdate { row, message })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_in_row_shows_the_account_and_detail() {
        let status = AccountStatus::SignedIn {
            account: Some("a@uni.edu".into()),
            detail: Some("Lab · max".into()),
        };
        let row = account_row(RunsOn::Claude, &status);
        assert_eq!(row.name, "Claude Code");
        assert_eq!(row.state, AccountState::SignedIn);
        assert_eq!(row.headline, "a@uni.edu");
        assert_eq!(row.detail.as_deref(), Some("Lab · max"));
        assert!(row.can_sign_in);
        assert_eq!(
            refreshed_message(&row),
            "Refreshed the Claude Code account."
        );
    }

    #[test]
    fn agy_cannot_sign_in_from_rlab() {
        let row = account_row(RunsOn::Agy, &AccountStatus::SignedOut);
        assert!(!row.can_sign_in);
        assert_eq!(row.headline, "Not signed in");
    }

    #[test]
    fn an_unavailable_cli_says_why_when_refreshed() {
        let status = AccountStatus::Unavailable("Codex CLI unavailable: not found".into());
        let row = account_row(RunsOn::Codex, &status);
        assert_eq!(row.state, AccountState::Unavailable);
        assert_eq!(
            refreshed_message(&row),
            "Unavailable: Codex CLI unavailable: not found"
        );
    }
}
