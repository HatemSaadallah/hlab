// How each card status and step state reads and looks, in one place.
import type { CardStatus, StepState } from "./ipc/bindings";
import type { Tone } from "./ui/tone";

export const cardStatus: Record<CardStatus, { label: string; tone: Tone; order: number }> = {
  "needs-you": { label: "Needs you", tone: "warning", order: 0 },
  blocked: { label: "Blocked", tone: "danger", order: 1 },
  implement: { label: "In progress", tone: "agent", order: 2 },
  check: { label: "Being checked", tone: "info", order: 3 },
  plan: { label: "Planned", tone: "neutral", order: 4 },
  stale: { label: "Out of date", tone: "warning", order: 5 },
  done: { label: "Done", tone: "success", order: 6 },
  abandoned: { label: "Abandoned", tone: "neutral", order: 7 },
};

export const stepState: Record<StepState, { label: string; tone: Tone }> = {
  pending: { label: "Not started", tone: "neutral" },
  active: { label: "Working", tone: "agent" },
  done: { label: "Done", tone: "success" },
  failed: { label: "Failed", tone: "danger" },
  "needs-you": { label: "Needs you", tone: "warning" },
  stale: { label: "Out of date", tone: "warning" },
};
