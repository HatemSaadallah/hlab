use super::*;
use crate::commands::compute::fixtures;

fn new_form() -> TargetForm {
    TargetForm {
        name: "lab".into(),
        host: "me@lab".into(),
        kind: FormKind::Ssh,
        ..form_for(&Catalog::default(), None).unwrap()
    }
}

#[test]
fn an_edit_form_is_filled_from_the_target_and_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, _) = fixtures::catalog(dir.path());
    let form = form_for(&catalog, Some("hpc")).unwrap();
    assert_eq!(form.kind, FormKind::Slurm);
    assert_eq!(form.label, "Hatem");
    assert_eq!(form.vpn, VpnChoice::GlobalProtect);
    assert_eq!(form.vpn_portal, "vpn.uni.edu");
    assert_eq!(form.scope, Scope::Everywhere);
    assert!(form_for(&catalog, Some("gone")).is_err());
}

#[test]
fn a_new_target_is_saved_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, files) = fixtures::catalog(dir.path());
    let saved = save(&files, &catalog, &new_form()).unwrap();
    assert_eq!(saved.message, "Saved lab for all my projects.");
    assert_eq!(saved.key, "target:lab");
    let lab = Catalog::read(&files).get("lab").cloned().unwrap();
    assert_eq!(lab.kind, TargetKind::Ssh);
    assert_eq!(lab.host.as_deref(), Some("me@lab"));
}

#[test]
fn a_name_already_taken_or_malformed_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, files) = fixtures::catalog(dir.path());
    let taken = TargetForm {
        name: "hpc".into(),
        ..new_form()
    };
    assert_eq!(
        save(&files, &catalog, &taken).unwrap_err(),
        "There is already a target named hpc."
    );
    let spaced = TargetForm {
        name: "my box".into(),
        ..new_form()
    };
    assert!(
        save(&files, &catalog, &spaced)
            .unwrap_err()
            .contains("letters, digits")
    );
    let local = TargetForm {
        name: "local".into(),
        ..new_form()
    };
    assert!(save(&files, &catalog, &local).is_err());
}

#[test]
fn whole_cpus_and_an_ssh_login_are_required() {
    let slurm = TargetForm {
        kind: FormKind::Slurm,
        cpus: "eight".into(),
        ..new_form()
    };
    assert_eq!(
        target_of(&slurm, None).unwrap_err(),
        "CPUs must be a whole number."
    );
    let no_host = TargetForm {
        host: "  ".into(),
        ..new_form()
    };
    assert!(
        target_of(&no_host, None)
            .unwrap_err()
            .starts_with("Enter the SSH login")
    );
}

#[test]
fn a_login_ssh_would_read_as_an_option_is_refused() {
    let option = TargetForm {
        host: "-oProxyCommand=touch /tmp/owned".into(),
        ..new_form()
    };
    let error = target_of(&option, None).unwrap_err();
    assert!(error.contains("leading `-`"), "{error}");
}

#[test]
fn slurm_fields_are_dropped_for_an_ssh_server() {
    let form = TargetForm {
        partition: "gpu".into(),
        cpus: "8".into(),
        ..new_form()
    };
    let target = target_of(&form, None).unwrap();
    assert_eq!((target.partition, target.cpus), (None, None));
}

#[test]
fn a_vpn_needs_the_field_its_client_uses() {
    let form = TargetForm {
        vpn: VpnChoice::GlobalProtect,
        ..new_form()
    };
    assert!(
        target_of(&form, None)
            .unwrap_err()
            .contains("GlobalProtect portal")
    );
    let form = TargetForm {
        vpn: VpnChoice::NetworkManager,
        vpn_connection: "Uni VPN".into(),
        vpn_portal: "ignored".into(),
        ..new_form()
    };
    let vpn = target_of(&form, None).unwrap().vpn.unwrap();
    assert_eq!(
        (vpn.client, vpn.connection.as_deref(), vpn.portal),
        (VpnClient::NetworkManager, Some("Uni VPN"), None)
    );
}

#[test]
fn renaming_and_moving_to_the_project_leave_no_old_entry() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, files) = fixtures::catalog(dir.path());
    let form = TargetForm {
        name: "server".into(),
        scope: Scope::Project,
        ..form_for(&catalog, Some("box")).unwrap()
    };
    let saved = save(&files, &catalog, &form).unwrap();
    assert_eq!(saved.message, "Saved server for this project only.");
    let after = Catalog::read(&files);
    assert!(after.get("box").is_none());
    assert_eq!(after.scope_of("server"), Scope::Project);
    assert_eq!(after.get("server").unwrap().host.as_deref(), Some("me@box"));
}

#[test]
fn editing_keeps_the_slurm_account_the_form_does_not_show() {
    let existing = Target {
        kind: TargetKind::Slurm,
        account: Some("lab-account".into()),
        ..Target::default()
    };
    let form = TargetForm {
        kind: FormKind::Slurm,
        ..new_form()
    };
    let target = target_of(&form, Some(&existing)).unwrap();
    assert_eq!(target.account.as_deref(), Some("lab-account"));
}

#[test]
fn removing_says_runs_keep_their_records() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, files) = fixtures::catalog(dir.path());
    let message = remove(&files, &catalog, "box").unwrap();
    assert_eq!(
        message,
        "Removed box. Runs that used it keep their records."
    );
    assert!(Catalog::read(&files).get("box").is_none());
    assert!(remove(&files, &Catalog::read(&files), "box").is_err());
}
