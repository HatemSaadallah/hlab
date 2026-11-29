import { describe, expect, it } from "vitest";
import type { ProposedRevision } from "$lib/ipc/bindings";
import { approveDetail, countsLine, notePlan, takenOut } from "./revision";

const none = { unchanged: 0, redo: 0, replaced: 0, new: 0, removed: 0, outOfDate: 0 };

describe("countsLine", () => {
  it("names only the changes that happen, in a fixed order", () => {
    expect(countsLine({ ...none, unchanged: 3, redo: 1, new: 2, outOfDate: 1 })).toBe("1 redone · 2 new · 1 out of date · 3 unchanged");
    expect(countsLine({ ...none, removed: 1 })).toBe("1 removed");
  });
});

describe("takenOut", () => {
  it("is true only for substeps the change takes out", () => {
    expect(takenOut("replaced")).toBe(true);
    expect(takenOut("removed")).toBe(true);
    expect(takenOut("redo")).toBe(false);
    expect(takenOut("out-of-date")).toBe(false);
  });
});

describe("notePlan", () => {
  it("adds the substeps the change takes out, so a note can name them", () => {
    const plan = { majorSteps: [{ id: "setup", title: "Setup", summary: "", label: "Setup (whole step)", substeps: [] }] };
    const revision = {
      plan,
      majorSteps: [
        { id: "setup", title: "Setup", substeps: [] },
        { id: "taken-out", title: "Taken out of the workflow", substeps: [{ id: "probe", title: "Probe analysis", change: "replaced" }] },
      ],
    } as unknown as ProposedRevision;
    const steps = notePlan(revision).majorSteps;
    expect(steps.map((step) => step.id)).toEqual(["setup", "taken-out"]);
    expect(steps[1]?.substeps.map((substep) => substep.title)).toEqual(["Probe analysis"]);
  });

  it("is the changed workflow itself when nothing is taken out", () => {
    const revision = { plan: { majorSteps: [] }, majorSteps: [{ id: "setup", title: "Setup", substeps: [{ id: "a", change: "redo" }] }] } as unknown as ProposedRevision;
    expect(notePlan(revision)).toBe(revision.plan);
  });
});

describe("approveDetail", () => {
  const revision = {
    fromRevision: 1,
    toRevision: 2,
    counts: { ...none, redo: 2, outOfDate: 1, replaced: 1 },
    rules: [{ file: "AGENTS.md", change: "Notebooks", text: "- Use notebooks." }],
    obsoleteRuns: [],
  } as unknown as ProposedRevision;

  it("says what approving does to each kind of substep", () => {
    const detail = approveDetail(revision);
    expect(detail).toContain("becomes revision 2; revision 1 is kept");
    expect(detail).toContain("2 substeps go back to work");
    expect(detail).toContain("1 substep reruns once");
    expect(detail).toContain("1 substep stops and is kept as abandoned");
    expect(detail).toContain("AGENTS.md gets the new rules");
    expect(detail).not.toContain("Runs still going");
  });
});
