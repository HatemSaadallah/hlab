use super::*;

const ALL_KINDS: [InstallKind; 11] = [
    InstallKind::MacApp,
    InstallKind::WindowsInstaller,
    InstallKind::WindowsOldInstaller,
    InstallKind::WindowsPortable,
    InstallKind::AppImage,
    InstallKind::LinuxUser,
    InstallKind::LinuxPackage(PackageManager::Apt),
    InstallKind::LinuxPackage(PackageManager::Dnf),
    InstallKind::LinuxPackage(PackageManager::Pacman),
    InstallKind::Unmanaged,
    InstallKind::Development,
];

#[test]
fn each_kind_of_install_gets_its_own_delivery() {
    assert_eq!(InstallKind::MacApp.delivery(), Delivery::Bundle);
    assert_eq!(InstallKind::WindowsInstaller.delivery(), Delivery::Bundle);
    assert_eq!(InstallKind::AppImage.delivery(), Delivery::Bundle);
    assert_eq!(InstallKind::LinuxUser.delivery(), Delivery::UserTarball);
    assert_eq!(
        InstallKind::LinuxPackage(PackageManager::Dnf).delivery(),
        Delivery::SystemPackage(PackageManager::Dnf)
    );
    for kind in [
        InstallKind::WindowsPortable,
        InstallKind::WindowsOldInstaller,
        InstallKind::Unmanaged,
        InstallKind::Development,
    ] {
        assert_eq!(kind.delivery(), Delivery::DownloadPage, "{kind:?}");
    }
}

#[test]
fn manifest_keys_match_what_the_release_workflow_publishes() {
    let key = |kind: InstallKind| kind.manifest_key("x86_64");
    assert_eq!(
        InstallKind::MacApp.manifest_key("aarch64").as_deref(),
        Some("darwin-aarch64-app")
    );
    assert_eq!(
        key(InstallKind::WindowsInstaller).as_deref(),
        Some("windows-x86_64-nsis")
    );
    assert_eq!(
        key(InstallKind::AppImage).as_deref(),
        Some("linux-x86_64-appimage")
    );
    assert_eq!(
        key(InstallKind::LinuxUser).as_deref(),
        Some("linux-x86_64-tarball")
    );
    let apt = InstallKind::LinuxPackage(PackageManager::Apt);
    assert_eq!(key(apt).as_deref(), Some("linux-x86_64-deb"));
    let dnf = InstallKind::LinuxPackage(PackageManager::Dnf);
    assert_eq!(key(dnf).as_deref(), Some("linux-x86_64-rpm"));
    let pacman = InstallKind::LinuxPackage(PackageManager::Pacman);
    assert_eq!(key(pacman).as_deref(), Some("linux-x86_64-arch"));
    for kind in ALL_KINDS {
        let downloads = kind.delivery() != Delivery::DownloadPage;
        assert_eq!(kind.manifest_key("x86_64").is_some(), downloads, "{kind:?}");
    }
}

#[test]
fn every_kind_has_plain_words_in_settings() {
    for kind in ALL_KINDS {
        assert!(!kind.label().is_empty());
        assert!(kind.how_it_updates().ends_with('.'), "{kind:?}");
    }
}

#[test]
fn a_background_install_waits_for_working_agents() {
    let decide_now = |working| decide(Delivery::Bundle, true, working, Trigger::Background);
    assert_eq!(decide_now(0), Decision::InstallNow);
    assert_eq!(decide_now(2), Decision::WaitForAgents { working: 2 });
    let tarball = decide(Delivery::UserTarball, true, 1, Trigger::Background);
    assert_eq!(tarball, Decision::WaitForAgents { working: 1 });
}

#[test]
fn quitting_installs_even_while_agents_work() {
    for delivery in [Delivery::Bundle, Delivery::UserTarball] {
        let decision = decide(delivery, true, 3, Trigger::Quitting);
        assert_eq!(decision, Decision::InstallNow, "{delivery:?}");
    }
}

#[test]
fn with_automatic_installs_off_nothing_installs_unless_clicked() {
    let background = decide(Delivery::Bundle, false, 0, Trigger::Background);
    assert_eq!(background, Decision::LeaveToResearcher);
    let quitting = decide(Delivery::UserTarball, false, 0, Trigger::Quitting);
    assert_eq!(quitting, Decision::LeaveToResearcher);
    let clicked = decide(Delivery::UserTarball, false, 0, Trigger::Clicked);
    assert_eq!(clicked, Decision::InstallNow);
}

#[test]
fn a_click_waits_for_working_agents_too() {
    let deliveries = [
        Delivery::Bundle,
        Delivery::UserTarball,
        Delivery::SystemPackage(PackageManager::Dnf),
    ];
    for delivery in deliveries {
        let decision = decide(delivery, true, 1, Trigger::Clicked);
        assert_eq!(
            decision,
            Decision::WaitForAgents { working: 1 },
            "{delivery:?}"
        );
    }
}

#[test]
fn a_package_install_never_prompts_for_a_password_unasked() {
    let apt = Delivery::SystemPackage(PackageManager::Apt);
    for trigger in [Trigger::Background, Trigger::Quitting] {
        assert_eq!(decide(apt, true, 0, trigger), Decision::AskFirst);
    }
    assert!(!apt.installs_unasked());
    assert_eq!(decide(apt, true, 0, Trigger::Clicked), Decision::InstallNow);
}

#[test]
fn installs_hlab_cannot_replace_only_open_the_download_page() {
    for trigger in [Trigger::Background, Trigger::Clicked, Trigger::Quitting] {
        let decision = decide(Delivery::DownloadPage, true, 0, trigger);
        assert_eq!(decision, Decision::OpenPage);
    }
}

#[test]
fn restarting_waits_until_no_agent_works() {
    assert!(restart_allowed(0).is_ok());
    let one = restart_allowed(1).unwrap_err();
    assert!(one.starts_with("An agent is working"), "{one}");
    let three = restart_allowed(3).unwrap_err();
    assert!(three.starts_with("3 agents are working"), "{three}");
}

#[test]
fn waiting_words_say_whether_it_installs_by_itself() {
    assert_eq!(
        waiting_words(Delivery::Bundle, true, 2),
        "Installs when the 2 working agents finish, or when you quit."
    );
    assert_eq!(
        waiting_words(Delivery::UserTarball, false, 1),
        "An agent is working. Install once it finishes."
    );
    let apt = Delivery::SystemPackage(PackageManager::Apt);
    assert_eq!(
        waiting_words(apt, true, 2),
        "2 agents are working. Install once they finish."
    );
}

/// The release workflow's manifest script publishes a download under every key an
/// install looks for (macOS is built for Apple silicon only).
#[test]
fn the_release_manifest_script_publishes_every_key() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/release-manifest.sh"
    );
    let script = std::fs::read_to_string(path).unwrap();
    for kind in ALL_KINDS {
        let arch = if kind == InstallKind::MacApp {
            "aarch64"
        } else {
            "x86_64"
        };
        if let Some(key) = kind.manifest_key(arch) {
            assert!(
                script.contains(&format!("\"{key}|")),
                "{key} is not published"
            );
        }
    }
}
