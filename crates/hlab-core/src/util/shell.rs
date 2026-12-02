//! Finding a POSIX shell (`bash` / `sh`) across platforms.
//!
//! On Windows, `Command::new("bash")` searches `C:\Windows\System32` before `PATH`, which
//! hits the WSL launcher (`System32\bash.exe`) instead of Git Bash and exits 1 when no
//! WSL distribution is installed. Resolve Git Bash explicitly and enable `SHELLOPTS=igncr`
//! so scripts checked out with CRLF line endings still run.

use std::process::Command;

use crate::error::Result;

/// A `Command` configured to invoke `bash`.
pub fn bash() -> Result<Command> {
    #[cfg(windows)]
    {
        windows_bash()
    }
    #[cfg(not(windows))]
    {
        Ok(Command::new("bash"))
    }
}

/// A `Command` configured to invoke a POSIX shell (`sh` on Unix, Git Bash on Windows).
pub fn posix_shell() -> Result<Command> {
    #[cfg(windows)]
    {
        windows_bash()
    }
    #[cfg(not(windows))]
    {
        Ok(Command::new("sh"))
    }
}

#[cfg(windows)]
fn windows_bash() -> Result<Command> {
    use crate::error::Error;

    let path = find_git_bash().ok_or_else(|| {
        Error::Config(
            "Git Bash was not found. Install Git for Windows (https://git-scm.com/download/win) \
             so hlab can run project scripts."
                .to_string(),
        )
    })?;
    let mut command = Command::new(path);
    let shellopts = match std::env::var("SHELLOPTS") {
        Ok(existing) if !existing.is_empty() => {
            if existing.split(':').any(|opt| opt == "igncr") {
                existing
            } else {
                format!("{existing}:igncr")
            }
        }
        _ => "igncr".to_string(),
    };
    command.env("SHELLOPTS", shellopts);
    Ok(command)
}

#[cfg(windows)]
fn find_git_bash() -> Option<std::path::PathBuf> {
    use std::path::{Path, PathBuf};

    if let Some(explicit) = std::env::var_os("HLAB_BASH").filter(|value| !value.is_empty()) {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }

    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join("bash.exe");
            if candidate.is_file() && !is_wsl_bash(&candidate) {
                return Some(candidate);
            }
        }
    }

    if let Ok(output) = Command::new("git").arg("--exec-path").output()
        && output.status.success()
    {
        let exec_path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !exec_path.is_empty() {
            for ancestor in Path::new(&exec_path).ancestors().take(5) {
                for rel in ["bin/bash.exe", "usr/bin/bash.exe"] {
                    let candidate = ancestor.join(rel);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    let mut roots = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(dir) = std::env::var_os(var) {
            roots.push(PathBuf::from(dir).join("Git"));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(local).join("Programs").join("Git"));
    }
    for root in roots {
        for rel in ["bin/bash.exe", "usr/bin/bash.exe"] {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

#[cfg(windows)]
fn is_wsl_bash(path: &std::path::Path) -> bool {
    let lower = path.to_string_lossy().replace('/', "\\").to_lowercase();
    lower.contains("\\windows\\system32\\")
        || lower.contains("\\windows\\syswow64\\")
        || lower.contains("\\microsoft\\windowsapps\\")
}
