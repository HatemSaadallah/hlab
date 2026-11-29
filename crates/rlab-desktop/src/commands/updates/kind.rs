//! How this copy of Assay was installed, worked out when it starts. Each way of installing
//! gets updated differently (`plan.rs`), so this decides what an update can do.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
    Other,
}

impl Os {
    pub fn current() -> Os {
        match std::env::consts::OS {
            "macos" => Os::Mac,
            "windows" => Os::Windows,
            "linux" => Os::Linux,
            _ => Os::Other,
        }
    }
}

/// The system package manager that owns Assay's files in /usr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    /// Debian and Ubuntu (.deb).
    Apt,
    /// Fedora and other RPM-based systems (.rpm).
    Dnf,
    /// Arch Linux (.pkg.tar.zst).
    Pacman,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// rlab.app, dragged out of the .dmg.
    MacApp,
    /// Installed with the Windows setup program (NSIS).
    WindowsInstaller,
    /// Installed with the Inno Setup program of 0.3.0 and earlier.
    WindowsOldInstaller,
    /// Unpacked from the Windows .zip.
    WindowsPortable,
    /// The Linux AppImage.
    AppImage,
    /// The Linux tarball's install.sh (or scripts/install-linux.sh) into ~/.local.
    LinuxUser,
    /// A .deb, .rpm or Arch package in /usr.
    LinuxPackage(PackageManager),
    /// Run from a folder Assay did not install into (an unpacked tarball, a build).
    Unmanaged,
    /// A debug build.
    Development,
}

/// What the running copy can see about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub os: Os,
    /// The running executable, symlinks resolved.
    pub exe: PathBuf,
    /// `$APPIMAGE`: the AppImage file this copy runs from.
    pub appimage: Option<PathBuf>,
    pub debug_build: bool,
    /// Where install.sh puts binaries: `$XDG_BIN_HOME`, else `~/.local/bin`.
    pub user_bin_dir: Option<PathBuf>,
    /// The package manager that owns the executable, when it is in /usr.
    pub package_owner: Option<PackageManager>,
    /// The NSIS installer leaves `uninstall.exe` beside the program.
    pub nsis_uninstaller: bool,
    /// Inno Setup leaves `unins000.exe`.
    pub inno_uninstaller: bool,
}

pub fn detect(facts: &Facts) -> InstallKind {
    if facts.debug_build {
        return InstallKind::Development;
    }
    match facts.os {
        Os::Mac if in_app_bundle(&facts.exe) => InstallKind::MacApp,
        Os::Windows if facts.nsis_uninstaller => InstallKind::WindowsInstaller,
        Os::Windows if facts.inno_uninstaller => InstallKind::WindowsOldInstaller,
        Os::Windows => InstallKind::WindowsPortable,
        Os::Linux => linux_kind(facts),
        Os::Mac | Os::Other => InstallKind::Unmanaged,
    }
}

fn linux_kind(facts: &Facts) -> InstallKind {
    if facts.appimage.is_some() {
        return InstallKind::AppImage;
    }
    if let Some(manager) = facts.package_owner {
        return InstallKind::LinuxPackage(manager);
    }
    let folder = facts.exe.parent();
    let user_bin = facts.user_bin_dir.as_deref();
    if folder.is_some() && folder == user_bin {
        return InstallKind::LinuxUser;
    }
    InstallKind::Unmanaged
}

/// `…/rlab.app/Contents/MacOS/rlab-desktop`.
fn in_app_bundle(exe: &Path) -> bool {
    let Some(macos) = exe.parent() else {
        return false;
    };
    let Some(contents) = macos.parent() else {
        return false;
    };
    let bundle = contents.parent();
    let is_app = bundle
        .and_then(Path::extension)
        .is_some_and(|ext| ext == "app");
    macos.file_name().is_some_and(|name| name == "MacOS")
        && contents.file_name().is_some_and(|name| name == "Contents")
        && is_app
}

/// Which package manager owns `exe`, reading the package databases under `root` (`/`
/// outside tests). RPM's database is binary, so `rpm_owns` asks `rpm` itself.
pub fn package_owner(
    root: &Path,
    exe: &Path,
    rpm_owns: impl FnOnce() -> bool,
) -> Option<PackageManager> {
    if !exe.starts_with("/usr") {
        return None;
    }
    // The package must own this very file: a build copied to /usr/local while the
    // package is installed too would otherwise update the package and still run the copy.
    let dpkg = root.join("var/lib/dpkg/info");
    let dpkg_lists = [dpkg.join("rlab.list"), dpkg.join("rlab:amd64.list")];
    if dpkg_lists.iter().any(|list| lists_file(list, exe)) {
        return Some(PackageManager::Apt);
    }
    if pacman_owns(&root.join("var/lib/pacman/local"), exe) {
        return Some(PackageManager::Pacman);
    }
    rpm_owns().then_some(PackageManager::Dnf)
}

/// Whether a dpkg `.list` (one absolute path per line) names `exe`.
fn lists_file(list: &Path, exe: &Path) -> bool {
    let text = std::fs::read_to_string(list).unwrap_or_default();
    text.lines().any(|line| Path::new(line.trim()) == exe)
}

/// pacman keeps `local/<name>-<version>-<release>/desc` with `%NAME%` then the name, and
/// `files` with each path relative to `/`.
fn pacman_owns(local: &Path, exe: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(local) else {
        return false;
    };
    let relative = exe.strip_prefix("/").unwrap_or(exe);
    entries.flatten().any(|entry| {
        let desc = std::fs::read_to_string(entry.path().join("desc")).unwrap_or_default();
        let mut lines = desc.lines().map(str::trim);
        let named_rlab = lines.any(|line| line == "%NAME%") && lines.next() == Some("rlab");
        let files = std::fs::read_to_string(entry.path().join("files")).unwrap_or_default();
        named_rlab && files.lines().any(|line| Path::new(line.trim()) == relative)
    })
}

/// The facts about the running copy, from the executable's path and the environment.
pub fn gather() -> Facts {
    let os = Os::current();
    let exe = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .unwrap_or_default();
    let appimage = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| path.is_file());
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let user_bin_dir = std::env::var_os("XDG_BIN_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".local/bin")))
        .map(|dir| dir.canonicalize().unwrap_or(dir));
    let package_owner = match os {
        Os::Linux => package_owner(Path::new("/"), &exe, || rpm_owns_rlab(&exe)),
        _ => None,
    };
    let folder = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    Facts {
        os,
        appimage,
        debug_build: cfg!(debug_assertions),
        user_bin_dir,
        package_owner,
        nsis_uninstaller: folder.join("uninstall.exe").is_file(),
        inno_uninstaller: folder.join("unins000.exe").is_file(),
        exe,
    }
}

fn rpm_owns_rlab(exe: &Path) -> bool {
    std::process::Command::new("rpm")
        .arg("-qf")
        .arg("--quiet")
        .arg(exe)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
#[path = "kind_tests.rs"]
mod tests;
