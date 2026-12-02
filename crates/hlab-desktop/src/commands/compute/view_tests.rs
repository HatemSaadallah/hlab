use hlab_core::compute::local;

use super::*;
use crate::commands::compute::fixtures;
use crate::commands::compute::store::Outcome;

fn context<'a>(catalog: &'a Catalog, reads: &'a Reads, files: &'a Files) -> Context<'a> {
    Context {
        catalog,
        reads,
        files,
        cards: &[],
    }
}

#[test]
fn the_list_has_every_target_then_this_computer_kaggle_and_hugging_face() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, files) = fixtures::catalog(dir.path());
    let reads = Reads::default();
    let overview = overview(&context(&catalog, &reads, &files));
    let keys: Vec<&str> = overview
        .items
        .iter()
        .map(|item| item.key.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "target:box",
            "target:hpc",
            "target:hpc-lab",
            "local",
            "kaggle",
            "hugging-face"
        ]
    );
    let hpc = &overview.items[1];
    assert_eq!(hpc.title, "Hatem · hpc");
    assert_eq!(
        hpc.subtitle,
        "Slurm cluster · hpc.uni.edu · stud · GlobalProtect VPN"
    );
    assert_eq!(
        (hpc.status.as_str(), hpc.tone),
        ("Not read yet", Tone::Neutral)
    );
    assert_eq!(
        overview.selected, "target:box",
        "the first target opens first"
    );
}

#[test]
fn a_closed_vpn_is_the_status_even_before_the_cluster_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, _) = fixtures::catalog(dir.path());
    let mut reads = Reads::default();
    let hpc = catalog.get("hpc").unwrap();
    reads.finish(Outcome::Vpn {
        name: "hpc".into(),
        vpn: hpc.vpn.clone().unwrap(),
        state: VpnState::Disconnected,
    });
    assert_eq!(
        target_status("hpc", hpc, &reads),
        ("Connect the VPN".to_string(), Tone::Warn)
    );
}

#[test]
fn a_cluster_read_shows_capacity_and_a_failed_one_could_not_connect() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, _) = fixtures::catalog(dir.path());
    let mut reads = Reads::default();
    let lab = catalog.get("hpc-lab").unwrap().clone();
    let finish = |reads: &mut Reads, load| {
        reads.finish(Outcome::Target {
            name: "hpc-lab".into(),
            target: Box::new(lab.clone()),
            vpn: None,
            load,
        })
    };
    finish(
        &mut reads,
        Load::Failed {
            error: "ssh: timeout".into(),
            at: 0.0,
        },
    );
    assert_eq!(target_status("hpc-lab", &lab, &reads).1, Tone::Bad);
    let snapshot = Box::new(fixtures::snapshot());
    finish(
        &mut reads,
        Load::Ready {
            value: TargetRead::Cluster(snapshot),
            at: 0.0,
        },
    );
    assert_eq!(
        target_status("hpc-lab", &lab, &reads).0,
        "3 GPUs free · 1 of your jobs running"
    );
}

#[test]
fn the_selected_target_has_its_detail_with_vpn_siblings_and_cluster() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, files) = fixtures::catalog(dir.path());
    let mut reads = Reads::default();
    reads.selected = Some(Item::Target("hpc".into()));
    reads.finish(Outcome::Target {
        name: "hpc".into(),
        target: Box::new(catalog.get("hpc").unwrap().clone()),
        vpn: Some(VpnState::Connected {
            via: "GlobalProtect · gw.uni.edu".into(),
        }),
        load: Load::Ready {
            value: TargetRead::Cluster(Box::new(fixtures::snapshot())),
            at: 7.0,
        },
    });
    let overview = overview(&context(&catalog, &reads, &files));
    let detail = overview.detail.target.unwrap();
    assert_eq!(detail.read.state, ReadState::Ready);
    assert_eq!(detail.read.checked_at, Some(7.0));
    assert_eq!(detail.vpn.unwrap().headline, "VPN connected");
    assert_eq!(detail.siblings.len(), 1);
    assert!(detail.cluster.is_some());
    assert_eq!(detail.ssh_command.as_deref(), Some("ssh hatem@hpc.uni.edu"));
    assert_eq!(detail.workdir, "/home/researcher/hlab");
    assert!(overview.detail.local.is_none());
}

#[test]
fn a_removed_selection_falls_back_to_the_first_item() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, _) = fixtures::catalog(dir.path());
    let mut reads = Reads::default();
    reads.selected = Some(Item::Target("gone".into()));
    assert_eq!(selected(&catalog, &reads), Item::Target("box".into()));
    assert_eq!(
        selected(&Catalog::default(), &Reads::default()),
        Item::Local
    );
}

#[test]
fn this_computer_warns_when_disk_runs_low() {
    let snapshot = local::Snapshot {
        disk_free_kb: 2 * 1_048_576,
        disk_total_kb: 100 * 1_048_576,
        ..local::Snapshot::default()
    };
    let (text, tone) = local_status(Some(&Load::Ready {
        value: snapshot,
        at: 0.0,
    }));
    assert_eq!((text.as_str(), tone), ("2.0 GB disk free", Tone::Warn));
}

#[test]
fn direct_network_reachability_shows_cluster_status_without_vpn_warning() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, files) = fixtures::catalog(dir.path());
    let mut reads = Reads::default();
    let hpc = catalog.get("hpc").unwrap().clone();
    reads.selected = Some(Item::Target("hpc".into()));
    reads.finish(Outcome::Target {
        name: "hpc".into(),
        target: Box::new(hpc.clone()),
        vpn: Some(VpnState::Direct),
        load: Load::Ready {
            value: TargetRead::Cluster(Box::new(fixtures::snapshot())),
            at: 12.0,
        },
    });
    assert_eq!(
        target_status("hpc", &hpc, &reads).0,
        "3 GPUs free · 1 of your jobs running"
    );
    let overview = overview(&context(&catalog, &reads, &files));
    let detail = overview.detail.target.unwrap();
    assert_eq!(detail.read.state, ReadState::Ready);
    let vpn = detail.vpn.unwrap();
    assert_eq!(vpn.headline, "Reachable on this network");
    assert!(!vpn.can_connect);
}
