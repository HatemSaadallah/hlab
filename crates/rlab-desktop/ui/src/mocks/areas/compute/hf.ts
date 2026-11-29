// Fake Hugging Face compute: a PRO account on prepaid credits, the GPU price list, and a
// running and a cancelled job.
import type { HfComputeView } from "$lib/ipc/bindings";

export const hfRules = { defaultFlavor: "a10g-small", askAboveUsd: 10, stopAtUsd: 25, problem: null as string | null };
export const cancelledJobs = new Set<string>();

const NOW = Math.floor(Date.now() / 1000);
const gpu = (name: string, label: string, accelerator: string, cpu: string, ram: string, usdPerHour: number) => ({ name, label, accelerator, cpu, ram, usdPerHour, gpu: true });

export function hfCompute(): HfComputeView {
  const running = !cancelledJobs.has("7c1d2e");
  const jobs = [
    {
      id: "7c1d2e",
      name: "lpl_shuffled-seed0-r12",
      flavor: "a10g-small",
      stageLabel: running ? "Running" : "Cancelled",
      tone: running ? ("good" as const) : ("neutral" as const),
      active: running,
      created: NOW - 72 * 60,
      runningSecs: 72 * 60,
      costUsd: 1.2,
      cardId: "r0013-conv-net-ablations",
      url: "https://huggingface.co/jobs/sam/7c1d2e",
    },
    {
      id: "6b0c6a",
      name: "lpl-decorr_off-seed0-r9",
      flavor: "a100-large",
      stageLabel: "Cancelled",
      tone: "neutral" as const,
      active: false,
      created: NOW - 3 * 3600,
      runningSecs: null,
      costUsd: null,
      cardId: null,
      url: "https://huggingface.co/jobs/sam/6b0c6a",
    },
  ];
  return {
    namespace: "sam",
    plan: { pro: true, prepaid: true, canPay: true, billsTo: "You", orgsCannotPay: ["two-lab"], periodEnd: NOW + 86400, billingUrl: "https://huggingface.co/settings/billing" },
    rules: { ...hfRules },
    hardware: [
      { name: "cpu-basic", label: "CPU Basic", accelerator: null, cpu: "2 vCPU", ram: "16 GB", usdPerHour: 0.01, gpu: false },
      gpu("t4-small", "Nvidia T4 - small", "1× T4 16 GB", "4 vCPU", "15 GB", 0.4),
      gpu("l4x1", "1x Nvidia L4", "1× L4 24 GB", "8 vCPU", "30 GB", 0.8),
      gpu("a10g-small", "Nvidia A10G - small", "1× A10G 24 GB", "4 vCPU", "15 GB", 1),
      gpu("a100-large", "Nvidia A100 - large", "1× A100 80 GB", "12 vCPU", "142 GB", 2.5),
      gpu("h200", "Nvidia H200", "1× H200 141 GB", "23 vCPU", "256 GB", 5),
    ],
    jobs,
    jobsCostUsd: jobs.reduce((sum, job) => sum + (job.costUsd ?? 0), 0),
  };
}
