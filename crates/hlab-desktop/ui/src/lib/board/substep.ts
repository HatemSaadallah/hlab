// How each substep state and playbook step kind looks: tone and icon. The words come
// from Rust (`statusLabel`, `stateLabel`); this file only picks colours and symbols.
import {
  Ban,
  CircleCheck,
  CircleDashed,
  CirclePause,
  CirclePlay,
  Clock,
  Hammer,
  History,
  LoaderCircle,
  MessageCircleQuestionMark,
  OctagonX,
  Play,
  ScanSearch,
  ShieldCheck,
} from "@lucide/svelte";
import type { Component } from "svelte";
import type { PlaybookStepKind, SubstepState } from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

type Look = { tone: Tone; icon: Component; working?: boolean };

export const substepLook: Record<SubstepState, Look> = {
  working: { tone: "agent", icon: LoaderCircle, working: true },
  "needs-you": { tone: "warning", icon: MessageCircleQuestionMark },
  paused: { tone: "warning", icon: CirclePause },
  blocked: { tone: "danger", icon: OctagonX },
  checking: { tone: "info", icon: ScanSearch },
  ready: { tone: "accent", icon: CirclePlay },
  queued: { tone: "neutral", icon: Clock },
  waiting: { tone: "neutral", icon: CircleDashed },
  "out-of-date": { tone: "warning", icon: History },
  done: { tone: "success", icon: CircleCheck },
  abandoned: { tone: "neutral", icon: Ban },
};

/** Tile borders: strong enough to read the state at a glance, calm enough to stack. */
export const toneBorder: Record<Tone, string> = {
  neutral: "border-line-strong",
  accent: "border-accent/55",
  agent: "border-agent/60",
  success: "border-success/45",
  warning: "border-warning/60",
  danger: "border-danger/60",
  info: "border-info/55",
};

export const stepKind: Record<PlaybookStepKind, { label: string; icon: Component }> = {
  work: { label: "Agent work", icon: Hammer },
  ask: { label: "Your decision", icon: MessageCircleQuestionMark },
  run: { label: "Run", icon: Play },
  gate: { label: "Automatic check", icon: ShieldCheck },
  check: { label: "Independent check", icon: ScanSearch },
};

/** Hues for major steps in plan order, shared by the board, the legend and the tiles. */
const MAJOR_HUES = [191, 29, 274, 130, 338, 54, 223, 162];

/** A major step's colour, a little darker on the light theme so it holds on white. */
export function majorColor(index: number, theme: "dark" | "light"): string {
  const hue = MAJOR_HUES[index % MAJOR_HUES.length];
  return theme === "dark" ? `hsl(${hue} 62% 62%)` : `hsl(${hue} 58% 46%)`;
}
