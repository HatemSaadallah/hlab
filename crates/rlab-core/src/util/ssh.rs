//! One shared SSH connection per host. Every `ssh` and `rsync` rlab runs reuses a master
//! connection that stays open for a while after the last use, so reading a cluster, syncing
//! a run and polling its job log in once instead of every time: clusters rate-limit (or
//! lock out) accounts that open many logins in a short time.

// Connection sharing exists only where OpenSSH has ControlMaster (not Windows).
#[cfg(unix)]
use std::path::{Path, PathBuf};

/// How long the shared connection stays open after its last use.
#[cfg(unix)]
const PERSIST: &str = "10m";

/// Where the connection sockets live: a folder only this user can open, under the
/// per-user runtime folder when there is one.
#[cfg(unix)]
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

#[cfg(unix)]
fn options_for(dir: &Path) -> Vec<String> {
    vec![
        "-o".to_string(),
        "ControlMaster=auto".to_string(),
        "-o".to_string(),
        format!("ControlPath={}", dir.join("%C").display()),
        "-o".to_string(),
        format!("ControlPersist={PERSIST}"),
        // A shared connection outlives network changes (Wi-Fi, VPN) that silently kill
        // it, and every command through a dead one hangs forever. Probing the server
        // makes a dead connection close within 45 s, so the next command opens a new one.
        "-o".to_string(),
        "ServerAliveInterval=15".to_string(),
        "-o".to_string(),
        "ServerAliveCountMax=3".to_string(),
        "-o".to_string(),
        "ConnectTimeout=20".to_string(),
    ]
}

/// Programs an agent's shell may use to reach other machines, which Assay wraps so they
/// share connections too (`rsync` and `git` reach hosts through `ssh`).
#[cfg(unix)]
const WRAPPED: [&str; 2] = ["ssh", "scp"];

/// The first `name` on `path_list` outside `skip`: the real program a wrapper calls.
#[cfg(unix)]
fn real_program(path_list: &std::ffi::OsStr, name: &str, skip: &Path) -> Option<PathBuf> {
    std::env::split_paths(path_list)
        .filter(|dir| dir != skip)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// A POSIX shell script that runs `program` with the shared-connection options first
/// (ssh keeps the first value it gets for an option).
#[cfg(unix)]
fn wrapper_script(program: &Path, options: &[String]) -> String {
    let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
    let options: Vec<String> = options.iter().map(|option| quote(option)).collect();
    format!(
        "#!/bin/sh\n# Written by Assay: one shared connection per host, as clusters limit logins.\nexec {} {} \"$@\"\n",
        quote(&program.to_string_lossy()),
        options.join(" ")
    )
}

/// Write the `ssh` and `scp` wrappers into `bin` for the programs on `path_list`.
#[cfg(unix)]
fn write_wrappers(bin: &Path, path_list: &std::ffi::OsStr, options: &[String]) -> bool {
    use std::os::unix::fs::PermissionsExt;
    if std::fs::create_dir_all(bin).is_err() {
        return false;
    }
    let mut wrote = false;
    for name in WRAPPED {
        let Some(program) = real_program(path_list, name, bin) else {
            continue;
        };
        let path = bin.join(name);
        let script = wrapper_script(&program, options);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(script.as_str())
            && crate::util::fs::write_atomic(&path, &script).is_err()
        {
            return false;
        }
        if std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).is_err() {
            return false;
        }
        wrote = true;
    }
    wrote
}

/// Put the connection-sharing `ssh` and `scp` wrappers first on `command`'s PATH, so an
/// agent's own shell commands to a cluster reuse one login. Nothing changes where
/// sharing is not possible.
pub fn share_connections(command: &mut std::process::Command) {
    #[cfg(unix)]
    {
        let options = shared_connection_options();
        if options.is_empty() {
            return;
        }
        let bin = socket_dir().join("bin");
        let path_list = std::env::var_os("PATH").unwrap_or_default();
        if !write_wrappers(&bin, &path_list, &options) {
            return;
        }
        let mut dirs = vec![bin];
        dirs.extend(std::env::split_paths(&path_list));
        if let Ok(joined) = std::env::join_paths(dirs) {
            command.env("PATH", joined);
        }
    }
    #[cfg(not(unix))]
    let _ = command;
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

    #[cfg(unix)]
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
    fn a_shared_connection_that_went_dead_closes_itself() {
        let options = options_for(Path::new("/run/user/1000/rlab-ssh-1000")).join(" ");
        assert!(options.contains("ServerAliveInterval=15"), "{options}");
        assert!(options.contains("ServerAliveCountMax=3"), "{options}");
        assert!(options.contains("ConnectTimeout=20"), "{options}");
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

    #[cfg(unix)]
    #[test]
    fn an_agents_ssh_runs_the_real_ssh_with_shared_connections() {
        let tools = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        std::fs::write(tools.path().join("ssh"), "").unwrap();
        let path_list = std::env::join_paths([bin.path(), tools.path()]).unwrap();
        let options = options_for(Path::new("/run/user/1000/rlab-ssh-1000"));
        assert!(write_wrappers(bin.path(), &path_list, &options));
        let script = std::fs::read_to_string(bin.path().join("ssh")).unwrap();
        let real = tools.path().join("ssh");
        assert!(
            script.contains(&format!("exec '{}'", real.display())),
            "{script}"
        );
        assert!(script.contains("'ControlMaster=auto'"), "{script}");
        assert!(script.trim_end().ends_with("\"$@\""), "{script}");
        assert!(!bin.path().join("scp").exists(), "no scp to wrap");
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
