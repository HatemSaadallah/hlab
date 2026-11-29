// How each backend and substep standing looks in the footer, in one place.
import type { BackendChoice, CheckerBackendChoice, EtaChip, SubstepStanding } from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

export const backendTone: Record<BackendChoice, Tone> = {
  claude: "agent",
  codex: "info",
  agy: "success",
};

export const checkerTone: Record<CheckerBackendChoice, Tone> = {
  claude: "agent",
  codex: "info",
  agy: "success",
  command: "neutral",
};

export const standing: Record<SubstepStanding, { label: string; tone: Tone }> = {
  working: { label: "Working", tone: "agent" },
  checking: { label: "Being checked", tone: "info" },
  "needs-you": { label: "Needs you", tone: "warning" },
  paused: { label: "Waiting for your message", tone: "warning" },
  queued: { label: "Queued for a free session", tone: "neutral" },
  ready: { label: "Ready to start", tone: "neutral" },
  waiting: { label: "Waiting on prerequisites", tone: "neutral" },
  "out-of-date": { label: "Out of date: reruns after the work it builds on", tone: "warning" },
  blocked: { label: "Blocked", tone: "danger" },
  done: { label: "Done", tone: "success" },
  abandoned: { label: "Abandoned", tone: "neutral" },
};

/** The ETA chip's tone: amber when it waits on the researcher or something overran. */
export function etaTone(eta: EtaChip): Tone {
  if (eta.state === "unavailable") return "danger";
  if (eta.state === "done") return "success";
  return eta.needsAttention ? "warning" : "accent";
}
