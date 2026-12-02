//! What the process needs before the window opens.

use std::path::PathBuf;

/// Apps started from a desktop menu or Finder do not get the shell's PATH, so `claude`,
/// `codex` and `uv` (usually in ~/.local/bin or Homebrew) would not be found. Add the
/// usual tool folders that exist and are missing.
pub fn extend_path() {
    let home = hlab_core::util::fs::home_dir();
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = &home {
        candidates.push(home.join(".local/bin"));
        candidates.push(home.join(".cargo/bin"));
        #[cfg(windows)]
        {
            candidates.push(home.join("AppData/Roaming/npm"));
            candidates.push(home.join("AppData/Local/hlab"));
        }
    }
    candidates.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = std::env::split_paths(&current).collect();
    for candidate in candidates {
        if candidate.is_dir() && !paths.contains(&candidate) {
            paths.push(candidate);
        }
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        // SAFETY: called first thing in main, before any other thread exists.
        unsafe { std::env::set_var("PATH", joined) };
    }
}

/// The project to open: the first argument, else the most recent project, else here.
pub fn project_root() -> PathBuf {
    let from_args = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|arg| !arg.to_string_lossy().starts_with('-'));
    from_args
        .or_else(|| hlab_app::projects::recent().into_iter().next())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}
