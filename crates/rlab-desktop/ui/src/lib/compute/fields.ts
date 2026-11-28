// The target form's text fields, in the order shown: (key, label, placeholder, hint).
// Which of them matter is decided in Rust when saving; this is only their wording.
import type { TargetForm } from "$lib/ipc/bindings";

/** The form's fields that hold typed text. */
export type TextKey = {
  [K in keyof TargetForm]: TargetForm[K] extends string ? (string extends TargetForm[K] ? K : never) : never;
}[keyof TargetForm];

export type TextField = {
  key: TextKey;
  label: string;
  placeholder: string;
  hint?: string;
  wide?: boolean;
  mono?: boolean;
};

export const connection: TextField[] = [
  { key: "name", label: "Name", placeholder: "hpc", hint: "Letters, digits, - and _. Runs and playbooks use it." },
  { key: "label", label: "Label (optional)", placeholder: "whose account, e.g. Hatem", hint: "Tells two accounts on one cluster apart." },
  { key: "host", label: "SSH login", placeholder: "you@cluster.university.edu or an alias from ~/.ssh/config", wide: true, mono: true },
  { key: "workdir", label: "Work folder", placeholder: "/home/you/rlab", hint: "Where runs and their outputs go. Your home folder when empty.", mono: true },
  { key: "envSetup", label: "Before each run", placeholder: "module load cuda; export PATH=$HOME/.local/bin:$PATH", hint: "One line of shell, run before every job.", mono: true },
];

export const slurm: TextField[] = [
  { key: "partition", label: "Partition", placeholder: "gpu" },
  { key: "qos", label: "QoS (optional)", placeholder: "normal" },
  { key: "gres", label: "GPU request", placeholder: "gpu:a100:1", mono: true },
  { key: "time", label: "Time limit", placeholder: "04:00:00", mono: true },
  { key: "mem", label: "Memory", placeholder: "32G", mono: true },
  { key: "cpus", label: "CPUs", placeholder: "8" },
];
