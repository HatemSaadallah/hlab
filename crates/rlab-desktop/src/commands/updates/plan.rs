//! What an update does for each kind of install, and when it may install: never while an
//! agent works (unless the researcher quits), and never with a password prompt nobody
//! asked for.

use super::kind::{InstallKind, Os, PackageManager};

/// How a new version reaches this install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Tauri's updater replaces the app bundle, the AppImage, or runs the setup program.
    Bundle,
    /// rlab unpacks the signed tarball and runs its install.sh as the researcher.
    UserTarball,
    /// rlab downloads the signed package and installs it with pkexec when asked.
    SystemPackage(PackageManager),
    /// rlab only says a new version exists and links to the download page.
    DownloadPage,
}

impl InstallKind {
    pub fn delivery(self) -> Delivery {
        match self {
            InstallKind::MacApp | InstallKind::WindowsInstaller | InstallKind::AppImage => {
                Delivery::Bundle
            }
            InstallKind::LinuxUser => Delivery::UserTarball,
            InstallKind::LinuxPackage(manager) => Delivery::SystemPackage(manager),
            InstallKind::WindowsOldInstaller
            | InstallKind::WindowsPortable
            | InstallKind::Unmanaged
            | InstallKind::Development => Delivery::DownloadPage,
        }
    }

    /// The platform key of this install's download in `latest.json`; `None` when rlab
    /// downloads nothing for it. `arch` is Rust's (`x86_64`, `aarch64`).
    pub fn manifest_key(self, arch: &str) -> Option<String> {
        let suffix = match self {
            InstallKind::MacApp => return Some(format!("darwin-{arch}-app")),
            InstallKind::WindowsInstaller => return Some(format!("windows-{arch}-nsis")),
            InstallKind::AppImage => "appimage",
            InstallKind::LinuxUser => "tarball",
            InstallKind::LinuxPackage(PackageManager::Apt) => "deb",
            InstallKind::LinuxPackage(PackageManager::Dnf) => "rpm",
            InstallKind::LinuxPackage(PackageManager::Pacman) => "arch",
            InstallKind::WindowsOldInstaller
            | InstallKind::WindowsPortable
            | InstallKind::Unmanaged
            | InstallKind::Development => return None,
        };
        Some(format!("linux-{arch}-{suffix}"))
    }

    /// This install, as Settings names it.
    pub fn label(self) -> &'static str {
        match self {
            InstallKind::MacApp => "macOS app",
            InstallKind::WindowsInstaller => "Windows, installed with the setup program",
            InstallKind::WindowsOldInstaller => "Windows, installed with the old setup program",
            InstallKind::WindowsPortable => "Windows, from the .zip",
            InstallKind::AppImage => "Linux AppImage",
            InstallKind::LinuxUser => "Linux, installed for you in ~/.local",
            InstallKind::LinuxPackage(PackageManager::Apt) => "Debian or Ubuntu package (.deb)",
            InstallKind::LinuxPackage(PackageManager::Dnf) => "Fedora package (.rpm)",
            InstallKind::LinuxPackage(PackageManager::Pacman) => "Arch Linux package",
            InstallKind::Unmanaged => "a copy rlab did not install",
            InstallKind::Development => "a development build",
        }
    }

    /// How updates arrive, in one sentence for Settings.
    pub fn how_it_updates(self) -> &'static str {
        match self.delivery() {
            Delivery::Bundle | Delivery::UserTarball => {
                "rlab downloads a new version in the background and installs it when no agent is working, or when you quit."
            }
            Delivery::SystemPackage(_) => {
                "rlab downloads the new package in the background; installing it asks for your password, so it waits for you to click Install."
            }
            Delivery::DownloadPage if self == InstallKind::WindowsOldInstaller => {
                "rlab tells you about new versions. Install the next one with the new setup program once; after that, updates install themselves."
            }
            Delivery::DownloadPage => {
                "rlab tells you about new versions and links to the download page; it cannot replace this copy itself."
            }
        }
    }
}

impl Delivery {
    /// Whether rlab may install without the researcher clicking anything.
    pub fn installs_unasked(self) -> bool {
        matches!(self, Delivery::Bundle | Delivery::UserTarball)
    }

    /// Whether installing closes rlab straight away: the Windows setup program replaces
    /// the running program, so it closes rlab and opens the new version.
    pub fn closes_rlab(self, os: Os) -> bool {
        self == Delivery::Bundle && os == Os::Windows
    }
}

/// What started an install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// A download finished, or the periodic look at whether agents are still working.
    Background,
    /// The researcher clicked Install.
    Clicked,
    /// The researcher is quitting rlab.
    Quitting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    InstallNow,
    /// Agents are working; install once they stop (or on quit).
    WaitForAgents {
        working: u32,
    },
    /// Installing asks for a password: only when the researcher clicks Install.
    AskFirst,
    /// "Install updates automatically" is off.
    LeaveToResearcher,
    /// Nothing to install here; the researcher downloads from the release page.
    OpenPage,
}

/// Whether to install a downloaded update now.
pub fn decide(
    delivery: Delivery,
    os: Os,
    automatic: bool,
    working: u32,
    trigger: Trigger,
) -> Decision {
    match (delivery, trigger) {
        (Delivery::DownloadPage, _) => Decision::OpenPage,
        (Delivery::SystemPackage(_), Trigger::Clicked) => Decision::InstallNow,
        (Delivery::SystemPackage(_), _) => Decision::AskFirst,
        (_, Trigger::Quitting) if automatic => Decision::InstallNow,
        (_, Trigger::Quitting) => Decision::LeaveToResearcher,
        (_, Trigger::Clicked) if working > 0 && delivery.closes_rlab(os) => {
            Decision::WaitForAgents { working }
        }
        (_, Trigger::Clicked) => Decision::InstallNow,
        (_, Trigger::Background) if !automatic => Decision::LeaveToResearcher,
        (_, Trigger::Background) if working > 0 => Decision::WaitForAgents { working },
        (_, Trigger::Background) => Decision::InstallNow,
    }
}

/// Restarting stops every agent, so it waits until none is working.
pub fn restart_allowed(working: u32) -> Result<(), String> {
    match working {
        0 => Ok(()),
        1 => Err(
            "An agent is working. Restart once it finishes; the update is already installed."
                .into(),
        ),
        count => Err(format!(
            "{count} agents are working. Restart once they finish; the update is already installed."
        )),
    }
}

/// Why an install waits, for the badge and Settings.
pub fn waiting_words(working: u32) -> String {
    match working {
        1 => "Installs when the working agent finishes, or when you quit.".into(),
        count => format!("Installs when the {count} working agents finish, or when you quit."),
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
