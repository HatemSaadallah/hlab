use super::*;

fn facts(os: Os, exe: &str) -> Facts {
    Facts {
        os,
        exe: PathBuf::from(exe),
        appimage: None,
        debug_build: false,
        user_bin_dir: Some(PathBuf::from("/home/r/.local/bin")),
        package_owner: None,
        nsis_uninstaller: false,
        inno_uninstaller: false,
    }
}

#[test]
fn a_mac_app_bundle_is_the_mac_app_and_anything_else_is_unmanaged() {
    let app = facts(
        Os::Mac,
        "/Applications/hlab.app/Contents/MacOS/hlab-desktop",
    );
    assert_eq!(detect(&app), InstallKind::MacApp);
    let loose = facts(Os::Mac, "/Users/r/hlab/target/release/hlab-desktop");
    assert_eq!(detect(&loose), InstallKind::Unmanaged);
    let odd = facts(Os::Mac, "/Applications/hlab/Contents/MacOS/hlab-desktop");
    assert_eq!(detect(&odd), InstallKind::Unmanaged);
}

#[test]
fn windows_tells_the_setup_program_the_old_installer_and_the_zip_apart() {
    let exe = r"C:\Users\r\AppData\Local\hlab\hlab-desktop.exe";
    let mut installed = facts(Os::Windows, exe);
    installed.nsis_uninstaller = true;
    assert_eq!(detect(&installed), InstallKind::WindowsInstaller);
    let mut old = facts(Os::Windows, exe);
    old.inno_uninstaller = true;
    assert_eq!(detect(&old), InstallKind::WindowsOldInstaller);
    assert_eq!(
        detect(&facts(Os::Windows, exe)),
        InstallKind::WindowsPortable
    );
}

#[test]
fn linux_prefers_the_appimage_then_the_package_then_the_user_install() {
    let mut appimage = facts(Os::Linux, "/tmp/.mount_hlabX/usr/bin/hlab-desktop");
    appimage.appimage = Some(PathBuf::from("/home/r/Apps/hlab.AppImage"));
    assert_eq!(detect(&appimage), InstallKind::AppImage);

    let mut package = facts(Os::Linux, "/usr/bin/hlab-desktop");
    package.package_owner = Some(PackageManager::Pacman);
    assert_eq!(
        detect(&package),
        InstallKind::LinuxPackage(PackageManager::Pacman)
    );

    let user = facts(Os::Linux, "/home/r/.local/bin/hlab-desktop");
    assert_eq!(detect(&user), InstallKind::LinuxUser);
    let unpacked = facts(Os::Linux, "/home/r/Downloads/hlab-0.3.0/bin/hlab-desktop");
    assert_eq!(detect(&unpacked), InstallKind::Unmanaged);
    let copied = facts(Os::Linux, "/usr/bin/hlab-desktop");
    assert_eq!(detect(&copied), InstallKind::Unmanaged);
}

#[test]
fn a_debug_build_is_never_updated() {
    let mut debug = facts(Os::Linux, "/home/r/.local/bin/hlab-desktop");
    debug.debug_build = true;
    assert_eq!(detect(&debug), InstallKind::Development);
}

#[test]
fn the_package_databases_name_the_owner_of_hlab_in_usr() {
    let root = tempfile::tempdir().unwrap();
    let exe = Path::new("/usr/bin/hlab-desktop");
    assert_eq!(package_owner(root.path(), exe, || false), None);
    assert_eq!(
        package_owner(root.path(), exe, || true),
        Some(PackageManager::Dnf)
    );

    let local = root.path().join("var/lib/pacman/local");
    std::fs::create_dir_all(local.join("hlab-0.3.0-1")).unwrap();
    std::fs::write(
        local.join("hlab-0.3.0-1/desc"),
        "%NAME%\nhlab\n\n%VERSION%\n0.3.0-1\n",
    )
    .unwrap();
    std::fs::write(
        local.join("hlab-0.3.0-1/files"),
        "%FILES%\nusr/\nusr/bin/\nusr/bin/hlab\nusr/bin/hlab-desktop\n",
    )
    .unwrap();
    std::fs::create_dir_all(local.join("hlabx-1.0-1")).unwrap();
    std::fs::write(local.join("hlabx-1.0-1/desc"), "%NAME%\nhlabx\n").unwrap();
    assert_eq!(
        package_owner(root.path(), exe, || false),
        Some(PackageManager::Pacman)
    );

    let dpkg = root.path().join("var/lib/dpkg/info");
    std::fs::create_dir_all(&dpkg).unwrap();
    std::fs::write(dpkg.join("hlab.list"), "/usr/bin/hlab-desktop\n").unwrap();
    assert_eq!(
        package_owner(root.path(), exe, || false),
        Some(PackageManager::Apt)
    );
}

#[test]
fn a_copy_the_package_does_not_own_is_not_the_package() {
    let root = tempfile::tempdir().unwrap();
    let dpkg = root.path().join("var/lib/dpkg/info");
    std::fs::create_dir_all(&dpkg).unwrap();
    std::fs::write(
        dpkg.join("hlab.list"),
        "/usr/bin/hlab\n/usr/bin/hlab-desktop\n",
    )
    .unwrap();
    let local = root.path().join("var/lib/pacman/local/hlab-0.3.0-1");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(local.join("desc"), "%NAME%\nhlab\n").unwrap();
    std::fs::write(local.join("files"), "%FILES%\nusr/bin/hlab-desktop\n").unwrap();
    let own_build = Path::new("/usr/local/bin/hlab-desktop");
    assert_eq!(package_owner(root.path(), own_build, || false), None);
}

#[test]
fn only_a_copy_in_usr_can_belong_to_a_package() {
    let root = tempfile::tempdir().unwrap();
    let home = Path::new("/home/r/.local/bin/hlab-desktop");
    assert_eq!(package_owner(root.path(), home, || true), None);
}

#[test]
fn pacman_ignores_packages_whose_name_only_starts_with_hlab() {
    let root = tempfile::tempdir().unwrap();
    let local = root.path().join("var/lib/pacman/local");
    std::fs::create_dir_all(local.join("hlab-tools-1.0-1")).unwrap();
    std::fs::write(local.join("hlab-tools-1.0-1/desc"), "%NAME%\nhlab-tools\n").unwrap();
    let exe = Path::new("/usr/bin/hlab-desktop");
    assert_eq!(package_owner(root.path(), exe, || false), None);
}
