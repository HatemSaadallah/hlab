//! The researcher's GitHub account, through the GitHub CLI (`gh`) and its own login: who
//! is signed in, signing in with the browser (device code), signing out, and listing
//! their repositories. Assay never sees or stores a token.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::error::{Error, Result};

const HOST: &str = "github.com";
/// Where `gh` sends the researcher to enter the one-time code.
pub const DEVICE_URL: &str = "https://github.com/login/device";

/// Whether and as whom the researcher is signed in to GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Account {
    /// The GitHub CLI is not installed, so Assay cannot sign in or create repositories.
    NoCli,
    SignedOut,
    SignedIn {
        login: String,
    },
}

fn gh(args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new("gh")
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .output()
}

/// The active GitHub account, from `gh auth status` (local, no network needed).
pub fn account() -> Result<Account> {
    let output = match gh(&["auth", "status", "--active", "--hostname", HOST]) {
        Ok(output) => output,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Account::NoCli),
        Err(source) => {
            return Err(Error::Io {
                path: "gh".into(),
                source,
            });
        }
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(parse_account(&text))
}

fn parse_account(text: &str) -> Account {
    let login = text
        .lines()
        .find_map(|line| line.split_once("account ").map(|(_, rest)| rest))
        .and_then(|rest| rest.split_whitespace().next());
    match login {
        Some(login) if text.contains("Logged in") => Account::SignedIn {
            login: login.to_string(),
        },
        _ => Account::SignedOut,
    }
}

/// A browser sign-in in progress: show `code`, open [`DEVICE_URL`], then [`finish`].
pub struct SignIn {
    pub code: String,
    child: Child,
}

/// Start `gh auth login` in the browser flow and wait until it prints the one-time code.
pub fn start_sign_in() -> Result<SignIn> {
    let mut login = Command::new("gh");
    login
        .args([
            "auth",
            "login",
            "--hostname",
            HOST,
            "--git-protocol",
            "https",
            "--web",
            "--skip-ssh-key",
        ])
        // Assay opens the page itself, so gh must not launch a browser of its own.
        .env("BROWSER", "true");
    start_with(login)
}

/// Run a `gh auth login`-like command until it prints the one-time code. Its stderr is
/// read to the end on a thread of its own: gh keeps writing there ("Authentication
/// complete") and would die of a broken pipe before saving the login if nobody read it.
fn start_with(mut command: Command) -> Result<SignIn> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(Error::io("gh"))?;
    let stderr = child.stderr.take().expect("stderr is piped");
    let (found, code) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut found = Some(found);
        for line in BufReader::new(stderr)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Some(code) = one_time_code(&line)
                && let Some(found) = found.take()
            {
                // The sign-in may have been given up already; then nobody waits for it.
                let _ = found.send(code);
            }
        }
    });
    match code.recv() {
        Ok(code) => Ok(SignIn { code, child }),
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(Error::Config(
                "gh did not give a sign-in code; try `gh auth login` in a terminal".to_string(),
            ))
        }
    }
}

/// The `XXXX-XXXX` code in a line of gh's output.
fn one_time_code(line: &str) -> Option<String> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .find(|word| {
            word.len() == 9
                && word.as_bytes()[4] == b'-'
                && word
                    .chars()
                    .filter(|c| *c != '-')
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        })
        .map(str::to_string)
}

/// Wait until the researcher has entered the code on GitHub (or gh gives up).
pub fn finish(mut sign_in: SignIn) -> Result<Account> {
    let status = sign_in.child.wait().map_err(Error::io("gh"))?;
    if !status.success() {
        return Err(Error::Config("GitHub sign-in did not complete".to_string()));
    }
    account()
}

impl SignIn {
    /// Whether gh is done, without waiting: `None` while it still waits for the
    /// researcher to enter the code, so a window can poll and offer to cancel meanwhile.
    pub fn try_finish(&mut self) -> Result<Option<Account>> {
        match self.exited()? {
            None => Ok(None),
            Some(true) => account().map(Some),
            Some(false) => Err(Error::Config("GitHub sign-in did not complete".to_string())),
        }
    }

    /// Whether gh has exited, and if so whether it succeeded.
    fn exited(&mut self) -> Result<Option<bool>> {
        let status = self.child.try_wait().map_err(Error::io("gh"))?;
        Ok(status.map(|status| status.success()))
    }

    /// Stop waiting: end gh's sign-in so it does not linger in the background.
    pub fn cancel(mut self) {
        // It may have exited already; then there is nothing to stop.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn sign_out(login: &str) -> Result<()> {
    let output =
        gh(&["auth", "logout", "--hostname", HOST, "--user", login]).map_err(Error::io("gh"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(Error::Config(format!(
        "gh auth logout: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    )))
}

/// One of the researcher's repositories on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepo {
    pub name_with_owner: String,
    pub is_private: bool,
    pub url: String,
}

/// The researcher's most recently updated repositories.
pub fn repositories(limit: usize) -> Result<Vec<RemoteRepo>> {
    let limit = limit.to_string();
    let output = gh(&[
        "repo",
        "list",
        "--limit",
        &limit,
        "--json",
        "nameWithOwner,isPrivate,url",
    ])
    .map_err(Error::io("gh"))?;
    if !output.status.success() {
        return Err(Error::Config(format!(
            "gh repo list: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    serde_json::from_slice(&output.stdout).map_err(|source| Error::Json {
        path: "gh repo list".into(),
        source,
    })
}

/// `owner/name` and the web page of a GitHub remote URL (https or ssh form).
pub fn web_repo(remote: &str) -> Option<(String, String)> {
    let rest = remote
        .strip_prefix("https://github.com/")
        .or_else(|| remote.strip_prefix("git@github.com:"))
        .or_else(|| remote.strip_prefix("ssh://git@github.com/"))?;
    let slug = rest.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = slug.split_once('/')?;
    if owner.is_empty() || name.is_empty() || name.contains('/') {
        return None;
    }
    Some((slug.to_string(), format!("https://github.com/{slug}")))
}

/// Remove the `origin` remote.
pub fn remove_remote(root: &Path) -> Result<()> {
    super::git(root, &["remote", "remove", "origin"]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signed_in_account_is_read_from_gh() {
        let text = "github.com\n  ✓ Logged in to github.com account octo-cat (keyring)\n  - Active account: true\n";
        assert_eq!(
            parse_account(text),
            Account::SignedIn {
                login: "octo-cat".into()
            }
        );
        assert_eq!(
            parse_account("You are not logged into any GitHub hosts."),
            Account::SignedOut
        );
    }

    #[test]
    fn the_one_time_code_is_found_in_either_gh_wording() {
        assert_eq!(
            one_time_code("! One-time code (AB12-CD34) copied to clipboard").as_deref(),
            Some("AB12-CD34")
        );
        assert_eq!(
            one_time_code("! First copy your one-time code: 9F3A-21C9").as_deref(),
            Some("9F3A-21C9")
        );
        assert_eq!(
            one_time_code("Open this URL to continue: https://github.com/login/device"),
            None
        );
    }

    fn sign_in_running(program: &str, args: &[&str]) -> SignIn {
        let child = Command::new(program).args(args).spawn().unwrap();
        SignIn {
            code: "AB12-CD34".into(),
            child,
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_sign_in_still_waiting_is_not_finished_and_can_be_cancelled() {
        let mut sign_in = sign_in_running("sleep", &["30"]);
        assert_eq!(sign_in.try_finish().unwrap(), None);
        let started = std::time::Instant::now();
        sign_in.cancel();
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn a_sign_in_that_gh_gave_up_on_says_so() {
        let mut sign_in = sign_in_running("false", &[]);
        let outcome = loop {
            match sign_in.try_finish() {
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
                other => break other,
            }
        };
        let error = outcome.unwrap_err().to_string();
        assert!(error.contains("did not complete"), "{error}");
    }

    /// gh prints the code, waits for the researcher, then reports more before it saves
    /// the login and exits.
    #[cfg(unix)]
    #[test]
    fn gh_can_keep_writing_after_the_code_was_read() {
        let mut fake = Command::new("sh");
        fake.args([
            "-c",
            "echo '! First copy your one-time code: AB12-CD34' >&2; sleep 0.3; \
             for n in 1 2 3 4 5; do echo 'Authentication complete.' >&2; done; exit 0",
        ]);
        let mut sign_in = start_with(fake).unwrap();
        assert_eq!(sign_in.code, "AB12-CD34");
        let exited = loop {
            match sign_in.exited().unwrap() {
                None => std::thread::sleep(std::time::Duration::from_millis(20)),
                Some(success) => break success,
            }
        };
        assert!(exited, "gh died writing to a closed pipe");
    }

    #[cfg(unix)]
    #[test]
    fn gh_that_never_gives_a_code_is_reported() {
        let mut fake = Command::new("sh");
        fake.args(["-c", "echo 'something else' >&2; exit 1"]);
        let error = start_with(fake).err().unwrap().to_string();
        assert!(error.contains("did not give a sign-in code"), "{error}");
    }

    #[test]
    fn github_remotes_map_to_their_page() {
        let expected = Some((
            "me/repo".to_string(),
            "https://github.com/me/repo".to_string(),
        ));
        assert_eq!(web_repo("https://github.com/me/repo.git"), expected);
        assert_eq!(web_repo("git@github.com:me/repo.git"), expected);
        assert_eq!(web_repo("https://gitlab.com/me/repo.git"), None);
    }
}
