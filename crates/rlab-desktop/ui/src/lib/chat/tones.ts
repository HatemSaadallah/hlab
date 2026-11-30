// How each agent and substep state looks, in one place.
import type { ActivityKind, StatusKind } from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

export const statusTone: Record<StatusKind, Tone> = {
  "not-started": "neutral",
  queued: "neutral",
  working: "agent",
  "needs-you": "warning",
  "limit-reached": "danger",
  snoozed: "neutral",
  idle: "accent",
  stopped: "neutral",
  done: "success",
  "done-unchecked": "success",
  "being-checked": "info",
  "waiting-for-check": "info",
  blocked: "danger",
  "needs-decision": "warning",
  abandoned: "neutral",
  paused: "neutral",
  "waiting-for-runs": "agent",
  "waiting-for-plan-review": "info",
  "waiting-on-prerequisites": "neutral",
  "stopped-early": "warning",
  "queued-long": "warning",
  quiet: "warning",
};

export const activityTone: Record<ActivityKind, Tone> = {
  "needs-you": "warning",
  "limit-reached": "danger",
  working: "agent",
  checking: "info",
  queued: "neutral",
};

/** A tinted panel and its border for a tone. */
export const toneCard: Record<Tone, string> = {
  neutral: "border-line bg-surface-2",
  accent: "border-accent/30 bg-accent/[0.06]",
  agent: "border-agent/30 bg-agent/[0.07]",
  success: "border-success/30 bg-success/[0.06]",
  warning: "border-warning/35 bg-warning/[0.07]",
  danger: "border-danger/35 bg-danger/[0.07]",
  info: "border-info/30 bg-info/[0.06]",
};

/** Usage at or above 95% is critical, at or above 75% a warning. */
export function usageTone(fraction: number): Tone {
  if (fraction >= 0.95) return "danger";
  if (fraction >= 0.75) return "warning";
  return "success";
}
