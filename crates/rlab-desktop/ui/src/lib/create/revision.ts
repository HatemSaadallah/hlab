// Presentation helpers for reviewing a change to the workflow: how each kind of change
// looks, the counts line, and what approving it will do, in the researcher's words.
import type { ChangeCounts, ProposedRevision, SubstepChange } from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

export const changeTone: Record<SubstepChange, Tone> = {
  unchanged: "neutral",
  redo: "warning",
  replaced: "danger",
  new: "success",
  removed: "danger",
  "out-of-date": "info",
};

/** Substeps the change takes out cannot carry a note: the planner no longer has them. */
export function takenOut(change: SubstepChange): boolean {
  return change === "replaced" || change === "removed";
}

/** "1 redone · 2 new · 1 out of date · 3 unchanged", leaving out what does not happen. */
export function countsLine(counts: ChangeCounts): string {
  const parts: [number, string][] = [
    [counts.redo, "redone"],
    [counts.replaced, "replaced"],
    [counts.removed, "removed"],
    [counts.new, "new"],
    [counts.outOfDate, "out of date"],
    [counts.unchanged, "unchanged"],
  ];
  return parts
    .filter(([count]) => count > 0)
    .map(([count, what]) => `${count} ${what}`)
    .join(" · ");
}

/** "1 substep goes" or "3 substeps go": the count with the verb that agrees with it. */
function substeps(count: number, one: string, many: string): string {
  return count === 1 ? `1 substep ${one}` : `${count} substeps ${many}`;
}

/** What approving does, for the confirmation. */
export function approveDetail(revision: ProposedRevision): string {
  const { counts } = revision;
  const parts = [`The workflow becomes revision ${revision.toRevision}; revision ${revision.fromRevision} is kept in its history.`];
  if (counts.redo > 0) parts.push(`${substeps(counts.redo, "goes back to work with the planner's note and is", "go back to work with the planner's note and are")} checked again.`);
  if (counts.outOfDate > 0) parts.push(`${substeps(counts.outOfDate, "reruns", "rerun")} once the work they build on has passed.`);
  if (counts.new > 0) parts.push(`${substeps(counts.new, "is added and starts", "are added and start")} when ready.`);
  const out = counts.replaced + counts.removed;
  if (out > 0) parts.push(`${substeps(out, "stops and is", "stop and are")} kept as abandoned.`);
  if (revision.rules.length > 0) parts.push(`${revision.rules.map((rule) => rule.file).join(", ")} gets the new rules.`);
  if (revision.obsoleteRuns.length > 0) parts.push("Runs still going keep going unless you cancel them.");
  return parts.join(" ");
}
