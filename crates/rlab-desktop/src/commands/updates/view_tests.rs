use std::path::PathBuf;

use super::*;
use crate::commands::updates::kind::PackageManager;
use crate::commands::updates::manifest::fixture::manifest_json;

fn context(kind: InstallKind, working: u32) -> Context {
    Context {
        current_version: "0.3.0".into(),
        kind,
        check: true,
        install_automatically: true,
        prefs_problem: None,
        working,
    }
}

/// The state after a check found 0.4.0 for `kind`.
fn found(kind: InstallKind) -> State {
    let mut state = State::new(None);
    state.begin_check();
    let key = kind.manifest_key("x86_64");
    state.checked(Ok(manifest_json("0.4.0")), "0.3.0", key.as_deref(), 1.0);
    state
}

#[test]
fn nothing_found_shows_no_badge_and_no_action() {
    let mut state = State::new(None);
    state.begin_check();
    state.checked(
        Ok(manifest_json("0.3.0")),
        "0.3.0",
        Some("linux-x86_64-appimage"),
        5.0,
    );
    let view = build(&state, &context(InstallKind::AppImage, 0));
    assert_eq!(view.phase, UpdatePhase::UpToDate);
    assert_eq!(view.badge, None);
    assert!(view.action.is_none());
    assert_eq!(view.checked_at, Some(5.0));
    assert_eq!(view.install_kind, "Linux AppImage");
}

#[test]
fn a_found_update_shows_the_badge_with_its_notes() {
    let view = build(
        &found(InstallKind::AppImage),
        &context(InstallKind::AppImage, 0),
    );
    assert_eq!(
        view.badge.as_ref().map(|badge| badge.label.as_str()),
        Some("Update to 0.4.0")
    );
    let release = view.release.unwrap();
    assert!(release.notes.unwrap().contains("Faster board"));
    let action = view.action.unwrap();
    assert_eq!(action.action, UpdateAction::Install);
    assert_eq!(action.blocked, None);
}

#[test]
fn a_downloaded_update_says_it_waits_for_working_agents() {
    let mut state = found(InstallKind::LinuxUser);
    state.downloaded(PathBuf::from("/c/rlab.tar.gz"));
    let view = build(&state, &context(InstallKind::LinuxUser, 2));
    assert_eq!(view.phase, UpdatePhase::Ready);
    assert_eq!(
        view.waiting.as_deref(),
        Some("Installs when the 2 working agents finish, or when you quit.")
    );
    let idle = build(&state, &context(InstallKind::LinuxUser, 0));
    assert_eq!(idle.waiting, None);
}

#[test]
fn a_package_update_asks_for_the_password_only_when_clicked() {
    let kind = InstallKind::LinuxPackage(PackageManager::Apt);
    let mut state = found(kind);
    state.downloaded(PathBuf::from("/c/rlab.deb"));
    let view = build(&state, &context(kind, 0));
    let action = view.action.unwrap();
    assert_eq!(action.action, UpdateAction::InstallWithPassword);
    assert_eq!(action.label, "Install (asks for your password)");
    assert!(view.waiting.unwrap().contains("asks for your password"));
}

#[test]
fn a_refused_password_prompt_shows_the_command_and_the_file() {
    let kind = InstallKind::LinuxPackage(PackageManager::Pacman);
    let mut state = found(kind);
    state.phase = Phase::Manual {
        file: PathBuf::from("/c/rlab-0.4.0-1-x86_64.pkg.tar.zst"),
        command: "sudo pacman -U /c/rlab-0.4.0-1-x86_64.pkg.tar.zst".into(),
        reason: "The password prompt was closed.".into(),
    };
    let view = build(&state, &context(kind, 0));
    let manual = view.manual.unwrap();
    assert_eq!(manual.file, "/c/rlab-0.4.0-1-x86_64.pkg.tar.zst");
    assert!(manual.command.starts_with("sudo pacman -U"));
    assert_eq!(
        view.badge.as_ref().map(|badge| badge.label.as_str()),
        Some("Update to 0.4.0")
    );
}

#[test]
fn a_portable_copy_only_links_to_the_download_page() {
    let view = build(
        &found(InstallKind::WindowsPortable),
        &context(InstallKind::WindowsPortable, 0),
    );
    assert_eq!(view.action.unwrap().action, UpdateAction::OpenPage);
    assert!(view.release_page.starts_with("https://"));
}

#[test]
fn restarting_after_an_install_is_blocked_while_agents_work() {
    let mut state = found(InstallKind::MacApp);
    state.phase = Phase::Installed;
    let busy = build(&state, &context(InstallKind::MacApp, 1));
    assert_eq!(
        busy.badge.as_ref().map(|badge| badge.label.as_str()),
        Some("Restart to update")
    );
    let action = busy.action.unwrap();
    assert_eq!(action.action, UpdateAction::Restart);
    assert!(action.blocked.is_some());
    let idle = build(&state, &context(InstallKind::MacApp, 0));
    assert_eq!(idle.action.unwrap().blocked, None);
}

#[test]
fn install_now_waits_while_agents_work() {
    let busy = context(InstallKind::WindowsInstaller, 1);
    let view = build(&found(InstallKind::WindowsInstaller), &busy);
    let action = view.action.unwrap();
    assert_eq!(action.action, UpdateAction::Install);
    assert!(action.blocked.unwrap().contains("working agent finishes"));

    let kind = InstallKind::LinuxPackage(PackageManager::Apt);
    let package = build(&found(kind), &context(kind, 2)).action.unwrap();
    assert_eq!(
        package.blocked.as_deref(),
        Some("2 agents are working. Install once they finish.")
    );
}

#[test]
fn download_progress_is_a_fraction_when_the_size_is_known() {
    let mut state = found(InstallKind::AppImage);
    state.downloading(25, Some(100));
    let view = build(&state, &context(InstallKind::AppImage, 0));
    assert_eq!(view.progress, Some(0.25));
    assert!(view.action.is_none(), "no second install while downloading");
    state.downloading(25, None);
    assert_eq!(
        build(&state, &context(InstallKind::AppImage, 0)).progress,
        None
    );
}

#[test]
fn after_an_update_the_badge_says_so_until_dismissed() {
    let state = State::new(Some("0.3.0".into()));
    let view = build(&state, &context(InstallKind::AppImage, 0));
    let badge = view.badge.unwrap();
    assert_eq!(badge.label, "Updated to 0.3.0");
    assert!(badge.done);
    assert_eq!(view.just_updated.as_deref(), Some("0.3.0"));
    assert!(view.can_check);
}

#[test]
fn a_failed_check_is_an_error_without_a_badge() {
    let mut state = State::new(None);
    state.begin_check();
    state.checked(
        Err("Assay could not reach the update server.".into()),
        "0.3.0",
        None,
        1.0,
    );
    let view = build(&state, &context(InstallKind::Unmanaged, 0));
    assert_eq!(view.phase, UpdatePhase::Failed);
    assert_eq!(
        view.error.as_deref(),
        Some("Assay could not reach the update server.")
    );
    assert_eq!(view.badge, None);
}
