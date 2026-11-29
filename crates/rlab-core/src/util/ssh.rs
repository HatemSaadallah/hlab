//! One shared SSH connection per host. Every `ssh` and `rsync` rlab runs reuses a master
//! connection that stays open for a while after the last use, so reading a cluster, syncing
//! a run and polling its job log in once instead of every time: clusters rate-limit (or
//! lock out) accounts that open many logins in a short time.

use std::path::{Path, PathBuf};

/// How long the shared connection stays open after its last use.
const PERSIST: &str = "10m";

/// Where the connection sockets live: a folder only this user can open, under the
/// per-user runtime folder when there is one.
fn socket_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(format!("rlab-ssh-{}", user_id()))
}

#[cfg(unix)]
fn user_id() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

#[cfg(not(unix))]
fn user_id() -> u32 {
    0
}

#[cfg(unix)]
fn private_dir(dir: &Path) -> bool {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let made = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir);
    made.is_ok()
        && std::fs::metadata(dir)
            .is_ok_and(|meta| meta.is_dir() && meta.permissions().mode() & 0o077 == 0)
}

/// `-o` options that make ssh share one connection per host, or none where that is not
/// possible (Windows' OpenSSH has no connection sharing, or the socket folder is not
/// private). `%C` is a hash of the host, port and user, so the path stays short.
pub fn shared_connection_options() -> Vec<String> {
    #[cfg(unix)]
    {
        let dir = socket_dir();
        if private_dir(&dir) {
            return options_for(&dir);
        }
    }
    Vec::new()
}

fn options_for(dir: &Path) -> Vec<String> {
    vec![
        "-o".to_string(),
        "ControlMaster=auto".to_string(),
        "-o".to_string(),
        format!("ControlPath={}", dir.join("%C").display()),
        "-o".to_string(),
        format!("ControlPersist={PERSIST}"),
    ]
}

/// The `rsync -e` command: ssh with the shared connection and no prompts. rsync splits
/// this on spaces, so a socket folder with a space in its path shares nothing.
pub fn rsync_shell() -> String {
    let mut parts = vec![
        "ssh".to_string(),
        "-o".to_string(),
        "BatchMode=yes".to_string(),
    ];
    let shared = shared_connection_options();
    if !shared.iter().any(|part| part.contains(' ')) {
        parts.extend(shared);
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_host_shares_one_connection_that_outlives_each_command() {
        let options = options_for(Path::new("/run/user/1000/rlab-ssh-1000")).join(" ");
        assert!(options.contains("ControlMaster=auto"), "{options}");
        assert!(
            options.contains("ControlPath=/run/user/1000/rlab-ssh-1000/%C"),
            "{options}"
        );
        assert!(options.contains("ControlPersist=10m"), "{options}");
    }

    #[cfg(unix)]
    #[test]
    fn the_socket_folder_is_private_to_this_user() {
        use std::os::unix::fs::PermissionsExt;
        let options = shared_connection_options();
        assert!(!options.is_empty());
        let mode = std::fs::metadata(socket_dir())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
    }

    #[test]
    fn rsync_runs_ssh_without_prompts_and_with_the_shared_connection() {
        let shell = rsync_shell();
        assert!(shell.starts_with("ssh -o BatchMode=yes"), "{shell}");
        if cfg!(unix) {
            assert!(shell.contains("ControlMaster=auto"), "{shell}");
        }
    }
}
