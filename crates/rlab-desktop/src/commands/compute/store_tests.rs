use std::path::Path;

use rlab_core::runs::vpn::VpnClient;

use super::*;
use crate::commands::compute::catalog::Files;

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
    reads.use_root(&dir.path().join("other"));
    assert_eq!(reads.selected, None);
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
