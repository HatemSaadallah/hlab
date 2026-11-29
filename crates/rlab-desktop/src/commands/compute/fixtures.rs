//! Real-shaped inputs for the Compute tests: a targets file and a cluster's ssh output.

use std::path::Path;

use rlab_core::compute::slurm::{self, Snapshot};

use super::catalog::{Catalog, Files};

pub const TARGETS: &str = "[targets.hpc]\nlabel = \"Hatem\"\nkind = \"slurm\"\nhost = \"hatem@hpc.uni.edu\"\nworkdir = \"/home/researcher/rlab\"\npartition = \"stud\"\nqos = \"stud\"\n\n[targets.hpc.vpn]\nclient = \"globalprotect\"\nportal = \"vpn.uni.edu\"\n\n[targets.hpc-lab]\nlabel = \"Lab\"\nkind = \"slurm\"\nhost = \"lab@hpc.uni.edu\"\npartition = \"stud\"\n\n[targets.box]\nkind = \"ssh\"\nhost = \"me@box\"\n";

/// `TARGETS` as the personal file of a project in `dir`.
pub fn catalog(dir: &Path) -> (Catalog, Files) {
    let files = Files {
        personal: Some(dir.join("targets.toml")),
        project: dir.join("research/targets.toml"),
    };
    std::fs::write(files.personal.as_ref().unwrap(), TARGETS).unwrap();
    (Catalog::read(&files), files)
}

/// Two GPU nodes with MIG slices, one draining; one running and one waiting job.
const OUTPUT: &str = "@@nodes
NodeName=gnode01 CPUAlloc=22 CPUTot=32 RealMemory=990000 AllocMem=205175 Gres=gpu:4g.40gb:4,gpu:3g.40gb:4 Partitions=stud State=MIXED
NodeName=gnode02 CPUAlloc=24 CPUTot=24 RealMemory=500000 AllocMem=500000 Gres=gpu:7g.80gb:1(S:0) Partitions=stud State=MIXED+DRAIN
@@assoc
stud|normal,stud
@@qos
stud|cpu=12,gres/gpu=2|2|1-00:00:00
@@jobs
797405|r0010-smoke-run-and-vram-time-r3|RUNNING|3:00:00|12:00:00|gres/gpu:4g.40gb:1|2|gnode01
797420|screen|PENDING|0:00|45:00|gres/gpu:4g.40gb:1|6|(QOSMaxGRESPerUser)
@@recent
796519|harness-recovery|COMPLETED|00:44:39|billing=8,cpu=4,gres/gpu=1,mem=96G,node=1
796600|r0009-lpl-r1|FAILED|00:01:10|cpu=2,gres/gpu=1
@@queue
RUNNING|None
PENDING|Resources
PENDING|Resources
PENDING|Dependency
@@share
0.058947
@@df
beegfs 120259084288 110032385536 10226698752 92% /mnt/beegfs
@@du
3250000
@@gresused
gnode01   gpu:4g.40gb:3(IDX:0-1,3),gpu:3g.40gb:2(IDX:4-5)
gnode02   gpu:7g.80gb:1(IDX:0)
";

pub fn snapshot() -> Snapshot {
    let mut snapshot = slurm::parse(OUTPUT, "stud");
    snapshot.partition = "stud".to_string();
    snapshot
}
