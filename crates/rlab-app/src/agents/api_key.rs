//! Storing an Anthropic API key for sessions that switch to API billing.
//!
//! The key goes in `~/.config/rlab/anthropic_api_key`, readable only by the user, and
//! never into a project. Claude Code reads it through `apiKeyHelper`, so the key is not
//! passed on any command line.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

fn key_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("rlab").join("anthropic_api_key"))
}

/// Save the key and return the helper command that prints it.
pub fn save(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("The key is empty.".to_string());
    }
    let path = key_path().ok_or("Neither XDG_CONFIG_HOME nor HOME is set.")?;
    let parent = path.parent().expect("key path has a parent");
    std::fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    let mut file = open_private(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    file.write_all(key.as_bytes())
        .map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(helper_for(&path))
}

/// The helper command for a key saved earlier, if there is one.
pub fn saved_helper() -> Option<String> {
    let path = key_path()?;
    path.exists().then(|| helper_for(&path))
}

/// Create or truncate `path` so only the user can read it.
#[cfg(unix)]
fn open_private(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    Ok(file)
}

/// On Windows the user's profile folder is already private to the user.
#[cfg(not(unix))]
fn open_private(path: &Path) -> std::io::Result<File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
}

#[cfg(unix)]
fn helper_for(path: &Path) -> String {
    let path = path.display().to_string().replace('\'', "'\\''");
    format!("cat '{path}'")
}

#[cfg(not(unix))]
fn helper_for(path: &Path) -> String {
    format!("type \"{}\"", path.display())
}

#[cfg(test)]
mod tests {
    use super::helper_for;

    #[cfg(unix)]
    #[test]
    fn helper_quotes_paths_with_single_quotes() {
        assert_eq!(
            helper_for(std::path::Path::new("/tmp/user's config/key")),
            "cat '/tmp/user'\\''s config/key'"
        );
    }
}
