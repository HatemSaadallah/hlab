// The colours a piece of state can take. Every status, badge and dot maps to one tone, so
// "needs you" looks the same everywhere.
export type Tone = "neutral" | "accent" | "agent" | "success" | "warning" | "danger" | "info";

export const toneText: Record<Tone, string> = {
  neutral: "text-muted",
  accent: "text-accent",
  agent: "text-agent",
  success: "text-success",
  warning: "text-warning",
  danger: "text-danger",
  info: "text-info",
};

export const toneSoft: Record<Tone, string> = {
  neutral: "bg-surface-3 text-muted",
  accent: "bg-accent/15 text-accent",
  agent: "bg-agent/15 text-agent",
  success: "bg-success/15 text-success",
  warning: "bg-warning/15 text-warning",
  danger: "bg-danger/15 text-danger",
  info: "bg-info/15 text-info",
};

export const toneDot: Record<Tone, string> = {
  neutral: "bg-faint",
  accent: "bg-accent",
  agent: "bg-agent",
  success: "bg-success",
  warning: "bg-warning",
  danger: "bg-danger",
  info: "bg-info",
};
