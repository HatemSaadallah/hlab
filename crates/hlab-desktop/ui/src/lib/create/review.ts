// Presentation helpers for the plan review: which steps are selected, how the note's
// chips read, and where the graph's tiles and arrows go.
import type { PlanGraph, PlanNode, ProposedPlan, SelectedStep, StepLevel } from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

export type StepKey = `${StepLevel}:${string}`;

export function stepKey(level: StepLevel, id: string): StepKey {
  return `${level}:${id}`;
}

export function toggle(selected: StepKey[], key: StepKey): StepKey[] {
  return selected.includes(key) ? selected.filter((known) => known !== key) : [...selected, key];
}

export function toSelectedSteps(selected: StepKey[]): SelectedStep[] {
  return selected.map((key) => {
    const [level, ...rest] = key.split(":");
    return { level: level as StepLevel, id: rest.join(":") };
  });
}

/** The selected steps in the plan's own order, with the label each chip shows. */
export function chips(plan: ProposedPlan, selected: StepKey[]): { key: StepKey; label: string }[] {
  const found: { key: StepKey; label: string }[] = [];
  for (const major of plan.majorSteps) {
    const majorKey = stepKey("major", major.id);
    if (selected.includes(majorKey)) found.push({ key: majorKey, label: major.label });
    for (const substep of major.substeps) {
      const key = stepKey("substep", substep.id);
      if (selected.includes(key)) found.push({ key, label: substep.title });
    }
  }
  return found;
}

export function noteHeading(count: number): string {
  return count === 1 ? "Note on 1 step" : `Shared note on ${count} steps`;
}

export function counted(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}

/** Major steps cycle through these, so substeps of one step share a colour. */
const MAJOR_TONES: Tone[] = ["accent", "agent", "info", "success"];

export function majorTone(index: number): Tone {
  return MAJOR_TONES[index % MAJOR_TONES.length] ?? "accent";
}

export const TILE = { width: 184, height: 54, columnGap: 56, rowGap: 14, padding: 16 };

export function tileAt(node: Pick<PlanNode, "column" | "row">): { x: number; y: number } {
  return {
    x: TILE.padding + node.column * (TILE.width + TILE.columnGap),
    y: TILE.padding + node.row * (TILE.height + TILE.rowGap),
  };
}

export function canvasSize(graph: Pick<PlanGraph, "columns" | "rows">): { width: number; height: number } {
  return {
    width: 2 * TILE.padding + graph.columns * TILE.width + Math.max(0, graph.columns - 1) * TILE.columnGap,
    height: 2 * TILE.padding + graph.rows * TILE.height + Math.max(0, graph.rows - 1) * TILE.rowGap,
  };
}

/** A curve from the right edge of `from` to the left edge of `to`. */
export function arrowPath(from: Pick<PlanNode, "column" | "row">, to: Pick<PlanNode, "column" | "row">): string {
  const start = tileAt(from);
  const end = tileAt(to);
  const x1 = start.x + TILE.width;
  const y1 = start.y + TILE.height / 2;
  const x2 = end.x - 6;
  const y2 = end.y + TILE.height / 2;
  const bend = Math.max(24, (x2 - x1) / 2);
  return `M ${x1} ${y1} C ${x1 + bend} ${y1}, ${x2 - bend} ${y2}, ${x2} ${y2}`;
}
