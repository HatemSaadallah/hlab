//! Updating Assay installed as a .deb, .rpm or Arch package. Its files in /usr belong to
//! the package manager, so only root can replace them: rlab runs the package manager
//! through pkexec (the system's password prompt), and only after the researcher clicks
//! Install. Without pkexec, or when the prompt is refused, it shows the command to run.

use std::path::Path;
use std::process::Command;

use super::kind::PackageManager;

/// The package manager's install command for a downloaded package file.
pub fn install_args(manager: PackageManager, file: &Path) -> Vec<String> {
    let file = file.display().to_string();
    let words: &[&str] = match manager {
        PackageManager::Apt => &["apt-get", "install", "-y"],
        PackageManager::Dnf => &["dnf", "install", "-y"],
        PackageManager::Pacman => &["pacman", "-U", "--noconfirm"],
    };
    let mut args: Vec<String> = words.iter().map(|word| word.to_string()).collect();
    args.push(file);
    args
}

/// The command the researcher can paste into a terminal instead.
pub fn manual_command(manager: PackageManager, file: &Path) -> String {
    let file = shell_quote(&file.display().to_string());
    match manager {
        PackageManager::Apt => format!("sudo apt install {file}"),
        PackageManager::Dnf => format!("sudo dnf install {file}"),
        PackageManager::Pacman => format!("sudo pacman -U {file}"),
    }
}

fn shell_quote(text: &str) -> String {
    let plain = text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-+~:@".contains(c));
    if plain {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Installed,
    /// The password prompt was dismissed or the password was wrong.
    Refused,
    /// pkexec is not installed.
    NoPkexec,
    Failed(String),
}

/// What pkexec's exit means: 126 is a dismissed prompt, 127 a refused one; anything else
/// non-zero is the package manager's own failure.
pub fn outcome(code: Option<i32>, stderr: &str) -> Outcome {
    match code {
        Some(0) => Outcome::Installed,
        Some(126 | 127) => Outcome::Refused,
        _ => {
            let said = stderr.trim();
            let detail = said
                .lines()
                .last()
                .unwrap_or("it stopped without saying why");
            Outcome::Failed(format!(
                "The package manager could not install the update: {detail}"
            ))
        }
    }
}

/// Run the install through pkexec. Only ever called after the researcher clicked Install.
pub fn install_with_pkexec(manager: PackageManager, file: &Path) -> Outcome {
    let result = Command::new("pkexec")
        .args(install_args(manager, file))
        .output();
    match result {
        Ok(output) => outcome(
            output.status.code(),
            &String::from_utf8_lossy(&output.stderr),
        ),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Outcome::NoPkexec,
        Err(err) => Outcome::Failed(format!("Cannot start pkexec: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_package_manager_installs_the_downloaded_file() {
        let file = Path::new("/home/r/.cache/rlab/rlab_0.4.0_amd64.deb");
        assert_eq!(
            install_args(PackageManager::Apt, file),
            [
                "apt-get",
                "install",
                "-y",
                "/home/r/.cache/rlab/rlab_0.4.0_amd64.deb"
            ]
        );
        let rpm = Path::new("/c/rlab-0.4.0-1.x86_64.rpm");
        assert_eq!(
            install_args(PackageManager::Dnf, rpm)[..3],
            ["dnf", "install", "-y"]
        );
        let arch = Path::new("/c/rlab-0.4.0-1-x86_64.pkg.tar.zst");
        assert_eq!(
            install_args(PackageManager::Pacman, arch),
            [
                "pacman",
                "-U",
                "--noconfirm",
                "/c/rlab-0.4.0-1-x86_64.pkg.tar.zst"
            ]
        );
    }

    #[test]
    fn the_manual_command_is_ready_to_paste() {
        let file = Path::new("/home/r/.cache/rlab/rlab_0.4.0_amd64.deb");
        assert_eq!(
            manual_command(PackageManager::Apt, file),
            "sudo apt install /home/r/.cache/rlab/rlab_0.4.0_amd64.deb"
        );
        let spaced = Path::new("/home/r/My Cache/it's.rpm");
        assert_eq!(
            manual_command(PackageManager::Dnf, spaced),
            r"sudo dnf install '/home/r/My Cache/it'\''s.rpm'"
        );
        let arch = Path::new("/c/rlab.pkg.tar.zst");
        assert_eq!(
            manual_command(PackageManager::Pacman, arch),
            "sudo pacman -U /c/rlab.pkg.tar.zst"
        );
    }

    #[test]
    fn pkexec_exit_codes_mean_installed_refused_or_failed() {
        assert_eq!(outcome(Some(0), ""), Outcome::Installed);
        assert_eq!(outcome(Some(126), ""), Outcome::Refused);
        assert_eq!(outcome(Some(127), "Not authorized"), Outcome::Refused);
        let failed = outcome(
            Some(100),
            "Reading lists...\nE: Unable to lock /var/lib/dpkg/lock\n",
        );
        assert_eq!(
            failed,
            Outcome::Failed("The package manager could not install the update: E: Unable to lock /var/lib/dpkg/lock".into())
        );
        assert!(matches!(outcome(None, ""), Outcome::Failed(_)));
    }
}
