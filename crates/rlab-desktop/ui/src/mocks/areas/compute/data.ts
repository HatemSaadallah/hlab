// Fake readings for the Compute tab: a university cluster with MIG slices seen by two
// accounts, an SSH server, this computer, Kaggle and Hugging Face.
import type { ClusterView, FileEntry, HuggingFaceAccount, KaggleView, LocalView, TargetForm } from "$lib/ipc/bindings";

const GB = 1024 ** 3;
const TB = 1024 ** 4;

export type FakeTarget = {
  name: string;
  form: TargetForm;
  /** What reading it gives; a string is the error. */
  read: ClusterView | { hostname: string } | string;
};

export function cluster(gpusUsedByMe: number): ClusterView {
  return {
    partition: "stud",
    capacity: {
      gpus: { label: "GPUs", free: 5, total: 22, tone: "good" },
      gpuTypes: [
        { label: "3g.40gb", free: 3, total: 7, tone: "good" },
        { label: "4g.40gb", free: 2, total: 14, tone: "warn" },
        { label: "7g.80gb", free: 0, total: 1, tone: "bad" },
      ],
      cpus: { label: "CPUs", free: 31, total: 120, tone: "good" },
      nodes: 3,
      memoryFreeBytes: 1.6 * TB,
      memoryTotalBytes: 2.3 * TB,
      memoryTone: "good",
      running: 41,
      waiting: 17,
      waitReasons: [
        { reason: "waiting for free GPUs or CPUs", count: 9 },
        { reason: "behind jobs with higher priority", count: 6 },
        { reason: "waiting for another job to finish", count: 2 },
      ],
    },
    limits: {
      qos: "stud",
      fairshare: 0.058947,
      fairshareNote: "Recent use lowers this account's priority, so its jobs may wait longer.",
      meters: [
        { label: "GPUs", used: gpusUsedByMe, max: 2, tone: gpusUsedByMe >= 2 ? "bad" : "good" },
        { label: "CPUs", used: 8, max: 12, tone: "warn" },
        { label: "Running jobs", used: gpusUsedByMe, max: 2, tone: gpusUsedByMe >= 2 ? "bad" : "good" },
      ],
      wallTime: "1 day",
    },
    nodes: [
      { name: "gnode01", state: "mixed", tone: "good", cpusAlloc: 22, cpusTotal: 32, memoryFreeBytes: 760 * GB, memoryTotalBytes: 966 * GB, freeGpus: [{ label: "4g.40gb", free: 1, total: 4, tone: "warn" }, { label: "3g.40gb", free: 2, total: 4, tone: "good" }] },
      { name: "gnode02", state: "mixed+drain", tone: "bad", cpusAlloc: 24, cpusTotal: 24, memoryFreeBytes: 0, memoryTotalBytes: 488 * GB, freeGpus: [] },
      { name: "gnode03", state: "idle", tone: "good", cpusAlloc: 0, cpusTotal: 64, memoryFreeBytes: 900 * GB, memoryTotalBytes: 900 * GB, freeGpus: [{ label: "4g.40gb", free: 1, total: 6, tone: "warn" }, { label: "3g.40gb", free: 1, total: 3, tone: "good" }] },
    ],
    jobs:
      gpusUsedByMe === 0
        ? []
        : [
            { id: "797405", name: "r0010-smoke-run-and-vram-time-r3", state: "running", stateLabel: "Running", cardId: "r0010-smoke-run-and-vram-time", cardTitle: "Smoke run and VRAM/time budget", elapsed: "3 h 12 min", timeLimit: "12 h", timeUsed: 0.27, gpus: "1 × 4g.40gb", cpus: 6, node: "gnode01", waitingFor: null },
            { id: "797420", name: "jupyter", state: "waiting", stateLabel: "Waiting", cardId: null, cardTitle: null, elapsed: "under a minute", timeLimit: "45 min", timeUsed: null, gpus: "1 × 4g.40gb", cpus: 2, node: null, waitingFor: "at your QoS GPU limit" },
          ],
    recent: [
      { id: "797001", name: "r0009-lpl-convnet-implementation-r2", stateLabel: "Completed", succeeded: true, elapsed: "44 min", resources: "cpu=4,gres/gpu=1,mem=96G" },
      { id: "796980", name: "r0009-lpl-convnet-implementation-r1", stateLabel: "Failed", succeeded: false, elapsed: "1 min", resources: "cpu=4,gres/gpu=1,mem=96G" },
      { id: "796519", name: "harness-recovery", stateLabel: "Cancelled", succeeded: false, elapsed: "12 min", resources: "cpu=2,mem=8G" },
    ],
    storage: { mount: "/mnt/beegfsstudents", usedBytes: 101 * TB, sizeBytes: 112 * TB, tone: "bad" },
    workdirBytes: 3.1 * GB,
  };
}

function form(name: string, fields: Partial<TargetForm>): TargetForm {
  return {
    editing: name,
    kind: "slurm",
    name,
    label: "",
    host: "",
    workdir: "",
    envSetup: "",
    partition: "",
    qos: "",
    gres: "",
    time: "",
    mem: "",
    cpus: "",
    vpn: "none",
    vpnPortal: "",
    vpnConnection: "",
    vpnInterface: "",
    scope: "everywhere",
    ...fields,
  };
}

export function targets(): FakeTarget[] {
  return [
    {
      name: "box",
      form: form("box", { kind: "ssh", label: "Lab workstation", host: "hatem@lab-box.local", workdir: "/scratch/hatem/rlab", scope: "project" }),
      read: { hostname: "lab-box" },
    },
    {
      name: "hpc",
      form: form("hpc", { label: "Hatem", host: "3355029@login.hpc.example.edu", workdir: "/home/3355029/rlab", partition: "stud", qos: "stud", gres: "gpu:4g.40gb:1", time: "04:00:00", mem: "32G", cpus: "8", vpn: "global-protect", vpnPortal: "vpn.example.edu", vpnInterface: "gpd0" }),
      read: cluster(1),
    },
    {
      name: "hpc-lab",
      form: form("hpc-lab", { label: "Lab account", host: "lab@login.hpc.example.edu", partition: "stud" }),
      read: cluster(0),
    },
    {
      name: "old-box",
      form: form("old-box", { kind: "ssh", host: "me@old-box.example.edu" }),
      read: "That SSH login's machine name is unknown. Check the spelling, or the alias in ~/.ssh/config. (ssh: Could not resolve hostname old-box.example.edu: Name or service not known)",
    },
  ];
}

export const local: LocalView = {
  gpus: [{ name: "NVIDIA GeForce RTX 4060 Laptop GPU", busyPercent: 37, memoryUsedBytes: 2.6 * GB, memoryTotalBytes: 8 * GB, temperatureC: 54, powerW: 23 }],
  memory: { usedBytes: 11.2 * GB, totalBytes: 15.5 * GB, tone: "good" },
  disk: { usedBytes: 115 * GB, totalBytes: 137 * GB, tone: "good" },
  lowDisk: false,
};

export const kaggle: KaggleView = {
  username: "hatemsaadallah",
  notebooks: [
    { title: "LPL ConvNet on STL-10", url: "https://www.kaggle.com/code/me/lpl-convnet", when: "2026-11-26 18:02:11", sizeBytes: null },
    { title: "Probe the layer-wise features", url: "https://www.kaggle.com/code/me/probe", when: "2026-11-20 09:40:00", sizeBytes: null },
  ],
  datasets: [{ title: "STL-10 preprocessed shards", url: "https://www.kaggle.com/datasets/me/stl10", when: "2026-11-15 15:12:07", sizeBytes: 2.48 * GB }],
  settingsUrl: "https://www.kaggle.com/settings",
};

export const huggingFace: HuggingFaceAccount = {
  username: "hatems",
  organizations: ["lpl-lab"],
  models: 4,
  datasets: 2,
  spaces: 1,
  url: "https://huggingface.co/hatems",
};

export const folders: Record<string, FileEntry[]> = {
  "": [
    { name: "neuroscience-project", isFolder: true, sizeBytes: 4096, modified: "2026-11-28 15:02" },
    { name: "runs", isFolder: true, sizeBytes: 4096, modified: "2026-11-28 16:05" },
    { name: "setup.sh", isFolder: false, sizeBytes: 812, modified: "2026-11-20 10:11" },
  ],
  runs: [
    { name: "r0010-smoke-run-and-vram-time-r3", isFolder: true, sizeBytes: 4096, modified: "2026-11-28 16:05" },
    { name: "slurm-797405.out", isFolder: false, sizeBytes: 12_288, modified: "2026-11-28 16:05" },
  ],
  "runs/r0010-smoke-run-and-vram-time-r3": [],
};

export const tail = `epoch 3/40  step 1200/3125  loss 2.1043  lr 3.0e-4  12.4 it/s
epoch 3/40  step 1300/3125  loss 2.0871  lr 3.0e-4  12.5 it/s
epoch 3/40  step 1400/3125  loss 2.0712  lr 3.0e-4  12.4 it/s
peak VRAM 31.8 GiB of 40 GiB (4g.40gb slice)
epoch 3/40  step 1500/3125  loss 2.0533  lr 3.0e-4  12.6 it/s`;

export { hfCompute } from "./hf";
