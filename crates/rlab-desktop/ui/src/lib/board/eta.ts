// A substep's own ETA in words: short for board rows and graph tiles, a full sentence
// for the substep header and hover text.
import { clockTime } from "$lib/chat/time";
import type { StepEta } from "$lib/ipc/bindings";

/** "under a minute", "25 min", "1 h 10 min" for minutes of work. */
export function workLeft(minutes: number): string {
  const rounded = Math.round(minutes);
  if (rounded < 1) return "under a minute";
  if (rounded < 60) return `${rounded} min`;
  const rest = rounded % 60;
  return rest === 0 ? `${Math.floor(rounded / 60)} h` : `${Math.floor(rounded / 60)} h ${rest} min`;
}

/**
 * When it should be done, "~16:40", for a row or a tile (the full sentence is the hover
 * text); its work left when no finish time is known; `null` when nothing is known yet.
 */
export function etaShort(eta: StepEta | null): string | null {
  if (!eta || eta.minutesLeft === null) return null;
  if (eta.overdue) return "overdue";
  return eta.finishUnix === null ? workLeft(eta.minutesLeft) : `~${clockTime(eta.finishUnix)}`;
}

/** "About 25 min of work left, done around 16:40 (its agent's estimate)." */
export function etaSentence(eta: StepEta): string {
  if (eta.minutesLeft === null) return "No estimate yet.";
  const work = eta.overdue
    ? `Past its estimate; about ${workLeft(eta.minutesLeft)} still expected`
    : `About ${workLeft(eta.minutesLeft)} of work left`;
  const finish = eta.finishUnix === null ? "" : `, done around ${clockTime(eta.finishUnix)}`;
  return `${work}${finish} (${eta.source}).`;
}
