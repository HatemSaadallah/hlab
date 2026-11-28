// How each kind of event, run state, gate state, finding and author looks, in one place.
import {
  BadgeCheck,
  BookOpen,
  Bot,
  CircleCheckBig,
  CircleDashed,
  CircleSlash,
  CircleX,
  Files,
  Flag,
  Hourglass,
  OctagonAlert,
  Play,
  Scale,
  ShieldCheck,
  SquareTerminal,
  UserRound,
  Wrench,
} from "@lucide/svelte";
import type { Component } from "svelte";
import type {
  EventKind,
  FindingSeverity,
  GateStatus,
  LogAuthor,
  RunStatus,
  TimelineFilter,
} from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

export const eventIcon: Record<EventKind, Component> = {
  step: Flag,
  check: ShieldCheck,
  gate: BadgeCheck,
  run: Play,
  agent: Bot,
  you: UserRound,
  decision: Scale,
  files: Files,
  commands: SquareTerminal,
  reads: BookOpen,
  estimate: Hourglass,
  tool: Wrench,
  blocked: OctagonAlert,
};

export const runStatus: Record<RunStatus, { tone: Tone; pulse: boolean }> = {
  running: { tone: "agent", pulse: true },
  succeeded: { tone: "success", pulse: false },
  failed: { tone: "danger", pulse: false },
};

export const gateStatus: Record<GateStatus, { label: string; tone: Tone; icon: Component }> = {
  passed: { label: "Passed", tone: "success", icon: CircleCheckBig },
  failed: { label: "Failed", tone: "danger", icon: CircleX },
  pending: { label: "Not yet", tone: "neutral", icon: CircleDashed },
  skipped: { label: "Skipped", tone: "warning", icon: CircleSlash },
};

export const severity: Record<FindingSeverity, { label: string; tone: Tone }> = {
  blocker: { label: "Blocker", tone: "danger" },
  major: { label: "Major", tone: "warning" },
  minor: { label: "Minor", tone: "neutral" },
};

export const author: Record<LogAuthor, { label: string; tone: Tone }> = {
  you: { label: "you", tone: "accent" },
  lead: { label: "lead", tone: "info" },
  agent: { label: "agent", tone: "agent" },
  rlab: { label: "rlab", tone: "neutral" },
};

/** What an empty filter says. */
export const emptyFilter: Record<TimelineFilter, string> = {
  key: "No key events yet",
  messages: "No messages on this card",
  commands: "No commands were run on this card",
  files: "No files were read or written on this card",
  everything: "Nothing recorded yet",
};

/** Split text on `code` spans so they can be drawn in mono. */
export function codeSpans(text: string): { text: string; code: boolean }[] {
  return text
    .split("`")
    .map((part, index) => ({ text: part, code: index % 2 === 1 }))
    .filter((part) => part.text.length > 0);
}
