import type { MetricChart, RunCard } from "$lib/ipc/bindings";
import { minAgo } from "./timeline";

// Modeled directly on /data/neuroscience-project/.../r0010-smoke-run-and-vram-time/runs/r4
const layers = ["l1", "l2", "l3", "l4", "l5", "l6", "l7", "l8"];
const cell = (text: string, hint: string | null = null) => ({ text, hint });

export const runR4: RunCard = {
  run: "r4",
  kind: "Full run",
  target: "hpc-sam",
  targetLabel: "Sam's HPC",
  targetKind: "Slurm cluster",
  status: "succeeded",
  statusLabel: "Succeeded",
  started: minAgo(31),
  ended: minAgo(22),
  jobId: "797791",
  codeVersion: "5a56541 with uncommitted changes",
  gpu: "NVIDIA GeForce RTX 4060 Laptop GPU, 8188 MiB",
  epoch: 3,
  folder: "research/experiments/r0010-smoke-run-and-vram-time/runs/r4",
  metricRows: 4,
  chartable: true,
  metricsError: null,
  workflowRevision: 2,
  superseded: null,
  changedFiles: ["metrics.jsonl"],
  metrics: [
    {
      id: "final",
      title: "Final values",
      layered: [
        {
          columns: layers,
          rows: [
            { name: "probe_acc", cells: ["0.231", "0.225", "0.222", "0.2075", "0.218", "0.2", "0.181", "0.1485"].map((t) => cell(t)) },
            { name: "dead_frac", cells: ["0", "0", "0", "0", "0.00195", "0.0332", "0.1543", "0.2656"].map((t) => cell(t)) },
            { name: "dim_pr", cells: ["1.887", "1.842", "2.038", "2.095", "2.06", "1.481", "1.612", "1.609"].map((t) => cell(t)) },
            { name: "mean_act", cells: ["0.3355", "0.6594", "0.837", "0.8428", "0.6955", "0.5616", "0.4608", "0.6666"].map((t) => cell(t)) },
            { name: "invariance", cells: ["0.2149", "0.1993", "0.1943", "0.2022", "0.193", "0.2048", "0.2001", "0.2163"].map((t) => cell(t)) },
          ],
        },
      ],
      scalars: [],
    },
    {
      id: "train",
      title: "Training",
      layered: [
        {
          columns: layers,
          rows: [
            {
              name: "loss",
              cells: [
                cell("2.842", "min 2.842 · max 3.56 · 3 samples"),
                cell("2.264", "min 2.264 · max 5.477 · 3 samples"),
                cell("2.186", "min 2.186 · max 7.65 · 3 samples"),
                cell("2.229", "min 2.229 · max 8.356 · 3 samples"),
                cell("2.676", "min 2.676 · max 9.067 · 3 samples"),
                cell("4.173", "min 4.173 · max 15.74 · 3 samples"),
                cell("4.504", "min 4.504 · max 9.939 · 3 samples"),
                cell("8.468", "min 8.132 · max 9.21 · 3 samples"),
              ],
            },
            {
              name: "pred",
              cells: [
                cell("0.1651", "min 0.1093 · max 0.1651 · 3 samples"),
                cell("0.3486", "min 0.0151 · max 0.3486 · 3 samples"),
                cell("0.4412", "min 0.00142 · max 0.4412 · 3 samples"),
                cell("0.392", "min 3.45e-4 · max 0.533 · 3 samples"),
                cell("0.3604", "min 3.03e-5 · max 0.5963 · 3 samples"),
                cell("0.3223", "min 7.60e-6 · max 0.9382 · 3 samples"),
                cell("0.2485", "min 3.55e-7 · max 0.4421 · 3 samples"),
                cell("0.6389", "min 7.53e-8 · max 0.6389 · 3 samples"),
              ],
            },
          ],
        },
      ],
      scalars: [],
    },
    {
      id: "",
      title: "Overall",
      layered: [],
      scalars: [
        { name: "epoch_seconds", last: "10.76", min: "10.76", max: "11.27", samples: 3 },
        { name: "gpu_peak_mib", last: "2189", min: "2189", max: "2189", samples: 3 },
        { name: "lr", last: "2.22e-4", min: "0", max: "2.22e-4", samples: 3 },
        { name: "monitor_seconds", last: "8.977", min: "8.977", max: "45.47", samples: 2 },
      ],
    },
  ],
};

export const runR3: RunCard = {
  run: "r3",
  kind: "Smoke run",
  target: "local",
  targetLabel: "This computer",
  targetKind: "Local workstation",
  status: "failed",
  statusLabel: "Failed (exit 1)",
  started: minAgo(68),
  ended: minAgo(65),
  jobId: null,
  codeVersion: "5a56541 with uncommitted changes",
  gpu: "NVIDIA GeForce RTX 4060 Laptop GPU, 8188 MiB",
  epoch: 1,
  folder: "research/experiments/r0010-smoke-run-and-vram-time/runs/r3",
  metricRows: 1,
  chartable: false,
  metricsError: null,
  workflowRevision: 2,
  superseded: null,
  changedFiles: [],
  metrics: [
    {
      id: "",
      title: "Overall",
      layered: [],
      scalars: [
        { name: "gpu_peak_mib", last: "7940", min: null, max: null, samples: 1 },
        { name: "batch_size", last: "256", min: null, max: null, samples: 1 },
      ],
    },
  ],
};

export const runRunning: RunCard = {
  run: "r1",
  kind: "Full run",
  target: "hpc-sam",
  targetLabel: "Sam's HPC",
  targetKind: "Slurm cluster",
  status: "running",
  statusLabel: "Running",
  started: minAgo(14),
  ended: null,
  jobId: "798104",
  codeVersion: "8bc19a2",
  gpu: "NVIDIA A100 80GB PCIe",
  epoch: 2,
  folder: "research/experiments/r0013-ablate-decorrelation/runs/r1",
  metrics: [],
  metricRows: 0,
  chartable: false,
  metricsError: null,
  workflowRevision: 2,
  superseded: null,
  changedFiles: [],
};

export const r4Charts: MetricChart[] = [
  {
    id: "train/loss",
    group: "Training",
    title: "loss",
    xLabel: "step",
    x: [40, 80, 120],
    lines: [
      { label: "l1", values: [3.56, 3.356, 2.842] },
      { label: "l2", values: [5.477, 3.645, 2.264] },
      { label: "l4", values: [8.356, 3.944, 2.229] },
      { label: "l6", values: [9.169, 15.738, 4.173] },
      { label: "l8", values: [9.21, 8.132, 8.468] },
    ],
  },
  {
    id: "val/probe_acc",
    group: "Validation",
    title: "probe_acc",
    xLabel: "step",
    x: [0, 120],
    lines: [
      { label: "l1", values: [0.251, 0.231] },
      { label: "l4", values: [0.254, 0.2075] },
      { label: "l6", values: [0.224, 0.2] },
      { label: "l8", values: [0.115, 0.1485] },
    ],
  },
  {
    id: "val/dead_frac",
    group: "Validation",
    title: "dead_frac",
    xLabel: "step",
    x: [0, 120],
    lines: [
      { label: "l5", values: [0.0098, 0.002] },
      { label: "l6", values: [0.0273, 0.0332] },
      { label: "l7", values: [0.2676, 0.1543] },
      { label: "l8", values: [0.3789, 0.2656] },
    ],
  },
  {
    id: "epoch_seconds",
    group: "Overall",
    title: "epoch_seconds",
    xLabel: "step",
    x: [40, 80, 120],
    lines: [{ label: "epoch_seconds", values: [11.27, 11.01, 10.76] }],
  },
];
