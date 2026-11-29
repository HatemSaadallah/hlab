// Searching, filtering and moving through the board: pure functions, tested in
// board.test.ts. Which group a status belongs to comes from Rust (`group`).
import type { BoardCard, BoardGroup, StatusGroup } from "$lib/ipc/bindings";
import { own } from "./own";

export type BoardFilter = "all" | StatusGroup;

export const filters: { id: BoardFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "attention", label: "Needs you" },
  { id: "active", label: "Active" },
  { id: "upcoming", label: "Up next" },
  { id: "finished", label: "Done" },
];

function matches(title: string, query: string): boolean {
  const needle = query.trim().toLowerCase();
  return needle === "" || title.toLowerCase().includes(needle);
}

/** Groups with only the substeps that match; empty groups go while narrowing. */
export function visibleGroups(groups: BoardGroup[], query: string, filter: BoardFilter): BoardGroup[] {
  const narrowing = query.trim() !== "" || filter !== "all";
  return groups
    .map((group) => ({
      ...group,
      substeps: group.substeps.filter((row) => matches(row.title, query) && (filter === "all" || row.group === filter)),
    }))
    .filter((group) => !narrowing || group.substeps.length > 0);
}

/** Planners and earlier tasks have no workflow status, so a status filter hides them. */
export function visibleOthers(others: BoardCard[], query: string, filter: BoardFilter): BoardCard[] {
  if (filter !== "all") return [];
  return others.filter((card) => matches(card.title, query));
}

/** How many substeps each filter would show. */
export function filterCounts(groups: BoardGroup[]): Record<BoardFilter, number> {
  const counts: Record<BoardFilter, number> = { all: 0, attention: 0, active: 0, upcoming: 0, finished: 0 };
  for (const row of groups.flatMap((group) => group.substeps)) {
    counts.all += 1;
    counts[row.group] += 1;
  }
  return counts;
}

/** Card ids in the order the board shows them, skipping folded groups. */
export function rowOrder(groups: BoardGroup[], folded: Record<string, boolean>, others: BoardCard[]): string[] {
  const substeps = groups.filter((group) => !own(folded, group.id)).flatMap((group) => group.substeps.map((row) => row.cardId));
  return [...substeps, ...others.map((card) => card.cardId)];
}

/** The id after (`step` 1) or before (`step` -1) `current`, stopping at the ends. */
export function neighbour(order: string[], current: string | null | undefined, step: 1 | -1): string | undefined {
  if (order.length === 0) return undefined;
  const at = current ? order.indexOf(current) : -1;
  if (at === -1) return step === 1 ? order[0] : order[order.length - 1];
  return order[Math.min(order.length - 1, Math.max(0, at + step))];
}

/** The plan being drafted, if any: the board offers to review it rather than a new prompt. */
export function draftingPlan(others: BoardCard[]): BoardCard | undefined {
  return others.find((card) => card.role === "planning");
}

/** The change to the approved workflow being drafted, if any. */
export function revisingChange(others: BoardCard[]): BoardCard | undefined {
  return others.find((card) => card.role === "revising");
}
