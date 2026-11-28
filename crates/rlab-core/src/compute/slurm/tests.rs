use super::*;

/// Output shaped like the university cluster's (two nodes shown, A100 MIG slices).
const OUTPUT: &str = "@@nodes
NodeName=gnode01 Arch=x86_64 CoresPerSocket=16 CPUAlloc=22 CPUEfctv=32 CPUTot=32 CPULoad=9.1 RealMemory=990000 AllocMem=205175 FreeMem=784825 Gres=gpu:4g.40gb:4,gpu:3g.40gb:4 Partitions=stud State=MIXED OS=Linux 5.14.0 #1 SMP CfgTRES=cpu=32,mem=990000M,billing=32,gres/gpu=8 AllocTRES=cpu=22,mem=205175M,gres/gpu=5
NodeName=gnode02 CPUAlloc=10 CPUTot=24 RealMemory=500000 AllocMem=132160 Gres=gpu:7g.80gb:1(S:0),gpu:4g.40gb:3(S:0-1),gpu:3g.40gb:3(S:0-1) Partitions=stud State=MIXED+DRAIN CfgTRES=cpu=24,gres/gpu=7 AllocTRES=cpu=10,gres/gpu=1
NodeName=cpu01 CPUAlloc=0 CPUTot=64 RealMemory=250000 Partitions=cpu State=IDLE
@@assoc
|debug,normal,stud
stud|debug,normal,stud
@@qos
normal|gres/gpu=6,gres/shard=64|10|
stud|cpu=12,gres/gpu=2|2|1-00:00:00
@@jobs
797405|screen|RUNNING|15:16|12:00:00|gres/gpu:4g.40gb:1|2|gnode04
797420|r0010-smoke-run-r3|PENDING|0:00|45:00|gres/gpu:4g.40gb:1|6|(QOSMaxGRESPerUser)
@@recent
796519|harness-recovery|COMPLETED|00:44:39|billing=8,cpu=4,gres/gpu=1,mem=96G,node=1
@@queue
RUNNING|None
RUNNING|None
PENDING|Resources
PENDING|Dependency
PENDING|Dependency
@@share
0.058947
@@df
beegfs_nodev 120259084288 15032385536 105226698752 13% /mnt/beegfsstudents
@@du
3250000
@@gresused
gnode01   gpu:4g.40gb:3(IDX:0-1,3),gpu:3g.40gb:2(IDX:4-5)
gnode02   gpu:7g.80gb:1(IDX:0),gpu:4g.40gb:0(IDX:N/A),gpu:3g.40gb:0(IDX:N/A)
";

#[test]
fn nodes_on_the_partition_with_their_free_slices_are_read() {
    let snapshot = parse(OUTPUT, "stud");
    assert_eq!(
        snapshot.nodes.len(),
        2,
        "the cpu node is on another partition"
    );
    let first = &snapshot.nodes[0];
    assert_eq!((first.cpus_alloc, first.cpus_total), (22, 32));
    assert_eq!(first.mem_free_mb, 990_000 - 205_175);
    assert_eq!(first.gpus["4g.40gb"], GpuCount { total: 4, used: 3 });
    assert_eq!(snapshot.nodes[1].state, "mixed+drain");
    let gpus = snapshot.gpus();
    assert_eq!(gpus["4g.40gb"], GpuCount { total: 7, used: 3 });
    assert_eq!(gpus["7g.80gb"], GpuCount { total: 1, used: 1 });
    assert_eq!(gpus["3g.40gb"], GpuCount { total: 7, used: 2 });
}

#[test]
fn the_partitions_qos_gives_the_accounts_limits() {
    let limits = parse(OUTPUT, "stud").limits.unwrap();
    assert_eq!(limits.qos, "stud");
    assert_eq!(
        (limits.max_gpus, limits.max_cpus, limits.max_jobs),
        (Some(2), Some(12), Some(2))
    );
    assert_eq!(limits.max_wall.as_deref(), Some("1-00:00:00"));
}

#[test]
fn jobs_queue_share_and_storage_are_read() {
    let snapshot = parse(OUTPUT, "stud");
    assert_eq!(snapshot.jobs.len(), 2);
    assert_eq!(snapshot.jobs[1].where_or_why, "QOSMaxGRESPerUser");
    assert_eq!(
        snapshot.in_use(),
        (1, 2, 1),
        "only the running job holds resources"
    );
    assert_eq!((snapshot.running, snapshot.pending), (2, 3));
    assert_eq!(snapshot.pending_reasons[0], ("Dependency".to_string(), 2));
    assert_eq!(snapshot.recent[0].name, "harness-recovery");
    assert_eq!(snapshot.fairshare, Some(0.058947));
    let storage = snapshot.storage.unwrap();
    assert_eq!(storage.mount, "/mnt/beegfsstudents");
    assert_eq!(snapshot.workdir_kb, Some(3_250_000));
}

#[test]
fn missing_sections_leave_fields_empty_rather_than_failing() {
    let snapshot = parse("@@nodes\n@@jobs\n", "stud");
    assert!(snapshot.nodes.is_empty() && snapshot.jobs.is_empty() && snapshot.limits.is_none());
}

/// Reads the real clusters in `~/.config/rlab/targets.toml` (read-only). Run with
/// `cargo test -p rlab-core live_cluster_snapshots -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_cluster_snapshots() {
    let path = crate::runs::targets::targets_path();
    let targets = crate::runs::targets::load(path.as_deref()).unwrap();
    for (name, target) in targets
        .iter()
        .filter(|(_, t)| t.kind == crate::types::TargetKind::Slurm)
    {
        let snapshot = snapshot(target, name).unwrap();
        let free: Vec<String> = snapshot
            .gpus()
            .iter()
            .map(|(k, c)| format!("{k} {}/{}", c.total - c.used, c.total))
            .collect();
        println!(
            "{name}: {} nodes, free {free:?}, queue {}R/{}P, limits {:?}, in use {:?}, jobs {}, share {:?}",
            snapshot.nodes.len(),
            snapshot.running,
            snapshot.pending,
            snapshot.limits,
            snapshot.in_use(),
            snapshot.jobs.len(),
            snapshot.fairshare
        );
    }
}
