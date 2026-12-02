use super::*;
use crate::commands::compute::fixtures;
use crate::commands::compute::jobs::{JobState, card_of};
use crate::commands::compute::store::Outcome;

fn cards() -> Vec<CardRef> {
    let card = |id: &str, title: &str| CardRef {
        id: id.into(),
        title: title.into(),
    };
    vec![
        card("r0010-smoke-run", "A shorter id that must not win"),
        card(
            "r0010-smoke-run-and-vram-time",
            "Smoke run and VRAM/time budget",
        ),
    ]
}

#[test]
fn capacity_counts_free_slices_and_gives_each_a_tone() {
    let view = view(&fixtures::snapshot(), &cards());
    let capacity = &view.capacity;
    assert_eq!((capacity.gpus.free, capacity.gpus.total), (3, 9));
    let full = capacity
        .gpu_types
        .iter()
        .find(|t| t.label == "7g.80gb")
        .unwrap();
    assert_eq!((full.free, full.tone), (0, Tone::Bad));
    assert_eq!(
        (capacity.cpus.free, capacity.cpus.total, capacity.cpus.tone),
        (10, 56, Tone::Warn)
    );
    assert_eq!((capacity.running, capacity.waiting), (1, 3));
    assert_eq!(
        capacity.wait_reasons[0].reason,
        "waiting for free GPUs or CPUs"
    );
    assert_eq!(capacity.wait_reasons[0].count, 2);
}

#[test]
fn limits_become_meters_with_thresholds() {
    let limits = view(&fixtures::snapshot(), &[]).limits.unwrap();
    assert_eq!(limits.qos, "stud");
    let gpus = &limits.meters[0];
    assert_eq!((gpus.used, gpus.max, gpus.tone), (1, Some(2), Tone::Good));
    let jobs = &limits.meters[2];
    assert_eq!((jobs.used, jobs.max), (1, Some(2)));
    assert_eq!(limits.wall_time, "1 day");
    assert!(limits.fairshare_note.is_some(), "0.06 is a low fair-share");
}

#[test]
fn a_meter_at_its_limit_is_bad_and_one_without_a_limit_is_neutral() {
    assert_eq!(used_tone(2, Some(2)), Tone::Bad);
    assert_eq!(used_tone(3, Some(4)), Tone::Warn);
    assert_eq!(used_tone(9, None), Tone::Neutral);
}

#[test]
fn jobs_link_to_the_card_with_the_longest_matching_id() {
    let jobs = view(&fixtures::snapshot(), &cards()).jobs;
    let running = &jobs[0];
    assert_eq!(
        running.card_title.as_deref(),
        Some("Smoke run and VRAM/time budget")
    );
    assert_eq!(running.state, JobState::Running);
    assert_eq!(running.time_used, Some(0.25));
    assert_eq!(running.gpus, "1 × 4g.40gb");
    assert_eq!(running.node.as_deref(), Some("gnode01"));
    let waiting = &jobs[1];
    assert_eq!(waiting.card_id, None, "screen was started outside hlab");
    assert_eq!(
        waiting.waiting_for.as_deref(),
        Some("at your QoS GPU limit")
    );
}

#[test]
fn a_card_id_only_matches_a_whole_name_part() {
    let cards = vec![CardRef {
        id: "r001".into(),
        title: "One".into(),
    }];
    assert!(card_of("r0010-x-r1", &cards).is_none());
    assert!(card_of("r001-r1", &cards).is_some());
}

#[test]
fn nodes_recent_jobs_and_storage_read_plainly() {
    let view = view(&fixtures::snapshot(), &[]);
    assert_eq!(view.nodes[1].tone, Tone::Bad, "a draining node");
    assert!(view.nodes[1].free_gpus.is_empty());
    assert_eq!(view.recent[0].name, "r0009-lpl-r1", "newest first");
    assert!(!view.recent[0].succeeded);
    assert_eq!(view.recent[0].state_label, "Failed");
    assert_eq!(view.storage.unwrap().tone, Tone::Bad, "92% full");
    assert_eq!(view.workdir_bytes, Some(3_250_000.0 * 1024.0));
}

#[test]
fn the_list_line_counts_free_gpus_and_running_jobs() {
    assert_eq!(
        summary(&fixtures::snapshot()),
        (
            "3 GPUs free · 1 of your jobs running".to_string(),
            Tone::Good
        )
    );
}

#[test]
fn sibling_accounts_show_their_own_use_once_read() {
    let dir = tempfile::tempdir().unwrap();
    let (catalog, _) = fixtures::catalog(dir.path());
    let mut reads = Reads::default();
    assert_eq!(siblings("hpc", &catalog, &reads)[0].summary, "open to read");
    reads.finish(Outcome::Target {
        name: "hpc-lab".into(),
        target: Box::new(catalog.get("hpc-lab").unwrap().clone()),
        vpn: None,
        load: crate::commands::compute::store::Load::Ready {
            value: TargetRead::Cluster(Box::new(fixtures::snapshot())),
            at: 0.0,
        },
    });
    let lab = &siblings("hpc", &catalog, &reads)[0];
    assert_eq!(lab.label, "Lab");
    assert_eq!(lab.summary, "1 of 2 GPUs, 1 job");
    assert_eq!(lab.key, "target:hpc-lab");
}
