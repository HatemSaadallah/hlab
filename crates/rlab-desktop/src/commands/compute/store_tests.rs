use std::path::Path;

use rlab_core::runs::vpn::VpnClient;

use super::*;
use crate::commands::compute::catalog::{Catalog, Files};
use crate::commands::compute::plan::missing;

const TARGETS: &str = "[targets.hpc]\nkind = \"slurm\"\nhost = \"me@hpc.uni.edu\"\npartition = \"stud\"\n\n[targets.hpc.vpn]\nclient = \"globalprotect\"\nportal = \"vpn.uni.edu\"\n\n[targets.hpc-lab]\nkind = \"slurm\"\nhost = \"lab@hpc.uni.edu\"\n\n[targets.box]\nkind = \"ssh\"\nhost = \"me@box\"\n";

fn catalog(dir: &Path) -> Catalog {
    let personal = dir.join("targets.toml");
    std::fs::write(&personal, TARGETS).unwrap();
    Catalog::read(&Files {
        personal: Some(personal),
        project: dir.join("research/targets.toml"),
    })
}

fn names(jobs: &[ReadJob]) -> Vec<String> {
    jobs.iter()
        .map(|job| match job {
            ReadJob::Target { name, .. } => format!("target {name}"),
            ReadJob::Vpn { name, .. } => format!("vpn {name}"),
            ReadJob::Local { .. } => "local".into(),
            ReadJob::Kaggle => "kaggle".into(),
            ReadJob::HuggingFace => "hugging face".into(),
        })
        .collect()
}

#[test]
fn opening_a_cluster_reads_it_and_its_sibling_accounts_and_this_computer() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let reads = Reads::default();
    let jobs = missing(&reads, &catalog, &Item::Target("hpc".into()), dir.path());
    assert_eq!(names(&jobs), ["target hpc", "target hpc-lab", "local"]);
}

#[test]
fn opening_this_computer_still_checks_every_vpn_once() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let mut reads = Reads::default();
    let jobs = missing(&reads, &catalog, &Item::Local, dir.path());
    assert_eq!(names(&jobs), ["vpn hpc", "local"]);
    for job in &jobs {
        assert!(reads.begin(job));
    }
    assert!(missing(&reads, &catalog, &Item::Local, dir.path()).is_empty());
}

#[test]
fn a_running_read_is_not_started_twice() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let mut reads = Reads::default();
    let job = refresh(&catalog, &Item::Target("box".into()), dir.path()).remove(0);
    assert!(reads.begin(&job));
    assert!(!reads.begin(&job));
}

#[test]
fn a_read_goes_stale_when_the_targets_settings_change() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let mut reads = Reads::default();
    let target = catalog.get("box").unwrap().clone();
    reads.finish(Outcome::Target {
        name: "box".into(),
        target: Box::new(target.clone()),
        vpn: None,
        load: Load::Ready {
            value: TargetRead::Server {
                hostname: "box01".into(),
            },
            at: 0.0,
        },
    });
    assert!(reads.target("box", &target).is_some());
    let moved = Target {
        host: Some("me@other".into()),
        ..target
    };
    assert!(reads.target("box", &moved).is_none());
}

#[test]
fn a_finished_target_read_also_records_its_vpn() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let mut reads = Reads::default();
    let target = catalog.get("hpc").unwrap().clone();
    let vpn = target.vpn.clone().unwrap();
    assert_eq!(vpn.client, VpnClient::GlobalProtect);
    reads.finish(Outcome::Target {
        name: "hpc".into(),
        target: Box::new(target),
        vpn: Some(VpnState::Disconnected),
        load: Load::NeedsVpn { at: 0.0 },
    });
    assert!(matches!(
        reads.vpn("hpc", &vpn),
        Some(VpnLoad::Known {
            state: VpnState::Disconnected,
            ..
        })
    ));
}

#[test]
fn another_project_starts_from_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut reads = Reads::default();
    reads.use_root(dir.path());
    reads.selected = Some(Item::Kaggle);
    reads.use_root(dir.path());
    assert_eq!(reads.selected, Some(Item::Kaggle));
    reads.opened = true;
    reads.use_root(&dir.path().join("other"));
    assert_eq!(reads.selected, None);
    assert!(reads.opened);
}

#[test]
fn nothing_is_read_for_the_overview_before_the_tab_opens() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let mut reads = Reads::default();
    assert!(due(&reads, &catalog, dir.path()).is_empty());
    reads.opened = true;
    assert!(!due(&reads, &catalog, dir.path()).is_empty());
}

#[test]
fn this_computer_is_read_for_real() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = ReadJob::Local {
        root: dir.path().to_path_buf(),
    }
    .run();
    let Outcome::Local(Load::Ready { value, .. }) = outcome else {
        panic!("this computer could not be read: {outcome:?}");
    };
    assert!(value.disk_total_kb > 0);
}

#[test]
fn reading_again_keeps_the_last_reading_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut reads = Reads::default();
    let job = ReadJob::Local {
        root: dir.path().to_path_buf(),
    };
    reads.finish(job.clone().run());
    assert!(reads.begin(&job));
    assert!(matches!(reads.local, Some(Load::Reading { last: Some(_) })));
}

fn ready_server(name: &str, target: &Target) -> Outcome {
    Outcome::Target {
        name: name.into(),
        target: Box::new(target.clone()),
        vpn: None,
        load: Load::Ready {
            value: TargetRead::Server {
                hostname: format!("{name}01"),
            },
            at: 0.0,
        },
    }
}

#[test]
fn after_a_remove_the_item_shown_instead_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let mut reads = Reads {
        opened: true,
        ..Reads::default()
    };
    reads.finish(ready_server("hpc-lab", catalog.get("hpc-lab").unwrap()));
    reads.selected = None;
    let jobs = due(&reads, &catalog, dir.path());
    assert_eq!(names(&jobs), ["target box", "vpn hpc", "local"]);
}

#[test]
fn a_shown_target_whose_settings_changed_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut reads = Reads {
        opened: true,
        ..Reads::default()
    };
    let before = catalog(dir.path());
    reads.finish(ready_server("box", before.get("box").unwrap()));
    reads.selected = Some(Item::Target("box".into()));
    assert!(!names(&due(&reads, &before, dir.path())).contains(&"target box".to_string()));
    let edited = TARGETS.replace("host = \"me@box\"", "host = \"me@box2\"");
    std::fs::write(dir.path().join("targets.toml"), edited).unwrap();
    let after = Catalog::read(&Files {
        personal: Some(dir.path().join("targets.toml")),
        project: dir.path().join("research/targets.toml"),
    });
    let jobs = due(&reads, &after, dir.path());
    assert_eq!(names(&jobs).first().map(String::as_str), Some("target box"));
}

#[test]
fn a_vpn_found_connected_reads_the_targets_that_waited_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let mut reads = Reads::default();
    let hpc = catalog.get("hpc").unwrap().clone();
    let vpn = hpc.vpn.clone().unwrap();
    reads.finish(Outcome::Target {
        name: "hpc".into(),
        target: Box::new(hpc),
        vpn: Some(VpnState::Disconnected),
        load: Load::NeedsVpn { at: 0.0 },
    });
    let still_down = reads.finish(Outcome::Vpn {
        name: "hpc".into(),
        vpn: vpn.clone(),
        state: VpnState::Disconnected,
    });
    assert!(still_down.is_empty());
    let up = reads.finish(Outcome::Vpn {
        name: "hpc".into(),
        vpn: vpn.clone(),
        state: VpnState::Direct,
    });
    assert_eq!(names(&up), ["target hpc"]);
    let up = reads.finish(Outcome::Vpn {
        name: "hpc".into(),
        vpn,
        state: VpnState::Connected { via: "gp0".into() },
    });
    assert_eq!(names(&up), ["target hpc"]);
}

#[test]
fn a_read_that_stopped_shows_as_failed_and_is_not_started_again_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = catalog(dir.path());
    let mut reads = Reads::default();
    let job = refresh(&catalog, &Item::Target("box".into()), dir.path()).remove(0);
    assert!(reads.begin(&job));
    reads.abandon(&job);
    let box_target = catalog.get("box").unwrap();
    assert!(matches!(
        reads.target("box", box_target),
        Some(Load::Failed { .. })
    ));
    let jobs = missing(&reads, &catalog, &Item::Target("box".into()), dir.path());
    assert!(!names(&jobs).contains(&"target box".to_string()));
}
