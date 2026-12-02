//! Git's and gh's errors in the researcher's words. The screen shows the first line as the
//! message and what git said below it, for whoever wants the detail.

/// Phrases in git's or gh's output, and what they mean for the researcher.
const KNOWN: &[(&[&str], &str)] = &[
    (
        &[
            "could not resolve host",
            "network is unreachable",
            "connection timed out",
        ],
        "Could not reach the remote. Check the internet connection and try again.",
    ),
    (
        &[
            "authentication failed",
            "could not read username",
            "terminal prompts disabled",
            "permission denied (publickey)",
            "invalid username or password",
        ],
        "The remote did not accept your credentials. Sign in to GitHub below, or check your SSH key.",
    ),
    (
        &[
            "repository not found",
            "does not appear to be a git repository",
        ],
        "The remote repository was not found. Check its URL, and that your account can see it.",
    ),
    (
        &["[rejected]", "non-fast-forward", "fetch first"],
        "The remote has commits that are not here yet. Sync (or pull) first, then push.",
    ),
    (
        &[
            "not possible to fast-forward",
            "have diverged",
            "divergent branches",
        ],
        "This branch and the remote have both changed. Merge them in a terminal with git pull, then sync.",
    ),
    (
        &[
            "would be overwritten by merge",
            "your local changes to the following files",
        ],
        "Pulling would overwrite files you changed. Commit or discard those changes first.",
    ),
    (
        &["please tell me who you are", "unable to auto-detect email"],
        "Git does not know who you are yet. Set your name and email with git config --global user.name and user.email.",
    ),
    (
        &["index.lock"],
        "Another git program is using this repository. Wait for it to finish, then try again.",
    ),
    (
        &["name already exists on this account"],
        "You already have a GitHub repository with that name. Pick another name, or connect the existing one.",
    ),
    (
        &[
            "to get started with github cli",
            "not logged into any github hosts",
        ],
        "You are not signed in to GitHub. Sign in below first.",
    ),
    (&["nothing to commit"], "There is nothing to commit."),
];

/// A message for an error from hlab-core, whose `Config` errors carry git's own words
/// behind a "configuration:" label the researcher does not need.
pub fn from_error(err: hlab_core::Error) -> String {
    match err {
        hlab_core::Error::Config(text) => explain(&text),
        other => explain(&other.to_string()),
    }
}

/// A message for the researcher: a plain sentence, then git's own words on the next line
/// when they add something.
pub fn explain(raw: &str) -> String {
    let raw = raw.trim();
    let lower = raw.to_lowercase();
    let known = KNOWN
        .iter()
        .find(|(phrases, _)| phrases.iter().any(|phrase| lower.contains(phrase)));
    match known {
        Some((_, plain)) => format!("{plain}\n{raw}"),
        None => capitalised(raw),
    }
}

/// hlab-core's own messages start in lower case ("enter a repository URL, …").
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Git failed without saying why.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rejected_push_says_to_sync_first_and_keeps_gits_words() {
        let raw =
            "git push: To github.com:me/lpl.git\n ! [rejected]        main -> main (fetch first)";
        let message = explain(raw);
        let (plain, detail) = message.split_once('\n').unwrap();
        assert!(plain.starts_with("The remote has commits that are not here yet"));
        assert!(detail.contains("[rejected]"));
    }

    #[test]
    fn missing_credentials_point_at_the_github_sign_in() {
        let raw = "git push: fatal: could not read Username for 'https://github.com': terminal prompts disabled";
        assert!(explain(raw).starts_with("The remote did not accept your credentials"));
    }

    #[test]
    fn hlab_cores_configuration_label_is_dropped() {
        let err = hlab_core::Error::Config("enter a name for the repository".into());
        assert_eq!(from_error(err), "Enter a name for the repository");
    }

    #[test]
    fn an_unknown_error_is_shown_as_it_is_with_a_capital() {
        assert_eq!(
            explain("enter a repository URL, e.g. git@github.com:you/project.git"),
            "Enter a repository URL, e.g. git@github.com:you/project.git"
        );
        assert_eq!(explain("  "), "Git failed without saying why.");
    }
}
