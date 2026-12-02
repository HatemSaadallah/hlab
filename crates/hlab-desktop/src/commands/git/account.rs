//! The GitHub account behind publishing, pushing and pulling, through the GitHub CLI. Who
//! is signed in is read once and kept, because the screens fetch again after every change
//! and `gh` should not run each time. Signing in shows a one-time code and then waits,
//! off every screen's way, until the researcher has entered it on GitHub or cancels.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hlab_core::git::github::{self, Account, SignIn};
use serde::Serialize;

/// How often a waiting sign-in looks whether gh has finished.
const POLL: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum AccountStatus {
    /// The GitHub CLI is not installed.
    NoCli,
    SignedOut,
    SignedIn {
        login: String,
    },
    /// `gh` could not be asked.
    Unknown {
        error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SignInCode {
    pub code: String,
    /// Where the code is entered.
    pub device_url: String,
}

/// The outcome of the last sign-in, for the account card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountNotice {
    pub text: String,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub status: AccountStatus,
    /// Starting gh's sign-in, before it has given a code.
    pub starting: bool,
    /// A sign-in waiting for the researcher to enter this code.
    pub sign_in: Option<SignInCode>,
    pub notice: Option<AccountNotice>,
}

enum Phase {
    Idle,
    Starting,
    Waiting {
        code: String,
        cancel: Arc<AtomicBool>,
    },
}

struct State {
    account: Option<AccountStatus>,
    phase: Phase,
    notice: Option<AccountNotice>,
}

pub struct Accounts {
    state: Mutex<State>,
}

pub static GITHUB: Accounts = Accounts::new();

fn status_of(account: hlab_core::Result<Account>) -> AccountStatus {
    match account {
        Ok(Account::NoCli) => AccountStatus::NoCli,
        Ok(Account::SignedOut) => AccountStatus::SignedOut,
        Ok(Account::SignedIn { login }) => AccountStatus::SignedIn { login },
        Err(err) => AccountStatus::Unknown {
            error: super::plain::from_error(err),
        },
    }
}

impl Accounts {
    pub const fn new() -> Accounts {
        Accounts {
            state: Mutex::new(State {
                account: None,
                phase: Phase::Idle,
                notice: None,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Every field is replaced whole, so a panic elsewhere cannot leave it half-set.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The account card, reading the account with `read` when it is not known yet or
    /// `refresh` asks for it. Call off the engine thread: `read` runs `gh`.
    pub fn view(
        &self,
        refresh: bool,
        read: impl FnOnce() -> hlab_core::Result<Account>,
    ) -> AccountView {
        let known = self.lock().account.clone().filter(|_| !refresh);
        let status = known.unwrap_or_else(|| status_of(read()));
        let mut state = self.lock();
        state.account = Some(status.clone());
        let (starting, sign_in) = match &state.phase {
            Phase::Idle => (false, None),
            Phase::Starting => (true, None),
            Phase::Waiting { code, .. } => (
                false,
                Some(SignInCode {
                    code: code.clone(),
                    device_url: github::DEVICE_URL.to_string(),
                }),
            ),
        };
        AccountView {
            status,
            starting,
            sign_in,
            notice: state.notice.clone(),
        }
    }

    /// Claim the one sign-in slot before gh is started.
    pub fn begin_sign_in(&self) -> Result<(), String> {
        let mut state = self.lock();
        if !matches!(state.phase, Phase::Idle) {
            return Err(
                "A GitHub sign-in is already waiting. Enter its code, or cancel it.".to_string(),
            );
        }
        state.phase = Phase::Starting;
        state.notice = None;
        Ok(())
    }

    /// gh gave its code. `None` when the researcher cancelled while gh was starting.
    pub fn show_code(&self, code: &str) -> Option<Arc<AtomicBool>> {
        let mut state = self.lock();
        if !matches!(state.phase, Phase::Starting) {
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        state.phase = Phase::Waiting {
            code: code.to_string(),
            cancel: cancel.clone(),
        };
        Some(cancel)
    }

    /// The sign-in ended: signed in, refused, or gh could not start.
    pub fn finish_sign_in(&self, outcome: hlab_core::Result<Account>) {
        let status = status_of(outcome);
        let mut state = self.lock();
        state.phase = Phase::Idle;
        state.notice = Some(match &status {
            AccountStatus::SignedIn { login } => AccountNotice {
                text: format!("Signed in to GitHub as {login}."),
                ok: true,
            },
            AccountStatus::Unknown { error } => AccountNotice {
                text: error.clone(),
                ok: false,
            },
            AccountStatus::NoCli | AccountStatus::SignedOut => AccountNotice {
                text: "GitHub sign-in did not complete.".to_string(),
                ok: false,
            },
        });
        // A failed sign-in says nothing new about who is signed in; read it again.
        state.account = match status {
            AccountStatus::SignedIn { .. } => Some(status),
            _ => None,
        };
    }

    /// gh could not start its sign-in; the command reports why.
    pub fn abandon_sign_in(&self) {
        self.lock().phase = Phase::Idle;
    }

    pub fn cancel_sign_in(&self) {
        let mut state = self.lock();
        if let Phase::Waiting { cancel, .. } = &state.phase {
            cancel.store(true, Ordering::Relaxed);
        }
        state.phase = Phase::Idle;
        state.notice = Some(AccountNotice {
            text: "Sign-in cancelled.".to_string(),
            ok: true,
        });
    }

    /// Who is signed in changed outside a sign-in (signing out): read it again next time.
    pub fn forget(&self) {
        self.lock().account = None;
    }
}

/// Wait for gh until the researcher has entered the code, or `cancel` is set. `None` when
/// cancelled: then gh is stopped and nothing changed.
pub fn wait_for(mut sign_in: SignIn, cancel: &AtomicBool) -> Option<hlab_core::Result<Account>> {
    loop {
        if cancel.load(Ordering::Relaxed) {
            sign_in.cancel();
            return None;
        }
        match sign_in.try_finish() {
            Ok(None) => std::thread::sleep(POLL),
            Ok(Some(account)) => return Some(Ok(account)),
            Err(err) => return Some(Err(err)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed_in() -> hlab_core::Result<Account> {
        Ok(Account::SignedIn {
            login: "octo-cat".into(),
        })
    }

    #[test]
    fn the_account_is_read_once_and_kept_until_refreshed() {
        let accounts = Accounts::new();
        assert_eq!(
            accounts.view(false, signed_in).status,
            AccountStatus::SignedIn {
                login: "octo-cat".into()
            }
        );
        let kept = accounts.view(false, || panic!("gh must not run again"));
        assert!(matches!(kept.status, AccountStatus::SignedIn { .. }));
        let refreshed = accounts.view(true, || Ok(Account::SignedOut));
        assert_eq!(refreshed.status, AccountStatus::SignedOut);
    }

    #[test]
    fn a_sign_in_shows_its_code_then_who_signed_in() {
        let accounts = Accounts::new();
        accounts.begin_sign_in().unwrap();
        assert!(accounts.view(false, || Ok(Account::SignedOut)).starting);
        assert!(accounts.begin_sign_in().is_err());
        accounts.show_code("AB12-CD34").unwrap();
        let waiting = accounts.view(false, || Ok(Account::SignedOut));
        assert_eq!(waiting.sign_in.unwrap().code, "AB12-CD34");
        accounts.finish_sign_in(signed_in());
        let done = accounts.view(false, || panic!("the sign-in told us who it is"));
        assert!(done.sign_in.is_none());
        assert_eq!(
            done.notice.unwrap().text,
            "Signed in to GitHub as octo-cat."
        );
    }

    #[test]
    fn cancelling_before_gh_gives_a_code_stops_the_sign_in() {
        let accounts = Accounts::new();
        accounts.begin_sign_in().unwrap();
        accounts.cancel_sign_in();
        assert!(accounts.show_code("AB12-CD34").is_none());
        assert!(accounts.begin_sign_in().is_ok());
    }

    #[test]
    fn cancelling_a_waiting_sign_in_tells_the_waiting_thread() {
        let accounts = Accounts::new();
        accounts.begin_sign_in().unwrap();
        let cancel = accounts.show_code("AB12-CD34").unwrap();
        accounts.cancel_sign_in();
        assert!(cancel.load(Ordering::Relaxed));
        let view = accounts.view(false, || Ok(Account::SignedOut));
        assert!(view.sign_in.is_none() && !view.starting);
    }

    #[test]
    fn a_failed_sign_in_says_so_and_reads_the_account_again() {
        let accounts = Accounts::new();
        accounts.view(false, || Ok(Account::SignedOut));
        accounts.begin_sign_in().unwrap();
        accounts.finish_sign_in(Ok(Account::SignedOut));
        let view = accounts.view(false, signed_in);
        assert!(!view.notice.unwrap().ok);
        assert!(matches!(view.status, AccountStatus::SignedIn { .. }));
    }
}
