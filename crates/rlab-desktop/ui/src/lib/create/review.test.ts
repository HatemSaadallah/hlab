import { describe, expect, it } from "vitest";
import type { ProposedPlan } from "$lib/ipc/bindings";
import { arrowPath, canvasSize, chips, counted, noteHeading, stepKey, TILE, tileAt, toggle, toSelectedSteps } from "./review";

const substep = (id: string, title: string) => ({ id, title, summary: "", kind: "Work", starts: "", dependsOn: [], produces: [], asks: [], gate: null, estimate: null });

const plan: ProposedPlan = {
  title: "Reproduce LPL",
  summary: "",
  revision: "r1",
  substepCount: 2,
  readyCount: 1,
  majorSteps: [
    { id: "setup", title: "Setup", summary: "", label: "Setup (whole step)", substeps: [substep("data", "Prepare CIFAR-10")] },
    { id: "runs", title: "Runs", summary: "", label: "Runs (whole step)", substeps: [substep("train", "Train")] },
  ],
  graph: { nodes: [], edges: [], columns: 2, rows: 1 },
};

describe("selection", () => {
  it("toggles a step in and out", () => {
    const once = toggle([], stepKey("substep", "data"));
    expect(once).toEqual(["substep:data"]);
    expect(toggle(once, "substep:data")).toEqual([]);
  });

  it("sends each selected step with its level, even when the id has a colon", () => {
    expect(toSelectedSteps(["major:setup", "substep:a:b"])).toEqual([
      { level: "major", id: "setup" },
      { level: "substep", id: "a:b" },
    ]);
  });

  it("lists chips in the plan's order, not the order they were clicked", () => {
    const labels = chips(plan, ["substep:train", "major:setup"]).map((chip) => chip.label);
    expect(labels).toEqual(["Setup (whole step)", "Train"]);
  });
});

describe("wording", () => {
  it("names one note or a shared one", () => {
    expect(noteHeading(1)).toBe("Note on 1 step");
    expect(noteHeading(3)).toBe("Shared note on 3 steps");
  });

  it("counts with the right plural", () => {
    expect(counted(1, "major step")).toBe("1 major step");
    expect(counted(4, "substep")).toBe("4 substeps");
  });
});

describe("graph geometry", () => {
  it("puts columns side by side and rows below each other", () => {
    expect(tileAt({ column: 0, row: 0 })).toEqual({ x: TILE.padding, y: TILE.padding });
    expect(tileAt({ column: 1, row: 2 }).x).toBe(TILE.padding + TILE.width + TILE.columnGap);
    expect(tileAt({ column: 1, row: 2 }).y).toBe(TILE.padding + 2 * (TILE.height + TILE.rowGap));
  });

  it("sizes the canvas to fit every tile", () => {
    const size = canvasSize({ columns: 2, rows: 1 });
    expect(size.width).toBe(2 * TILE.padding + 2 * TILE.width + TILE.columnGap);
    expect(size.height).toBe(2 * TILE.padding + TILE.height);
  });

  it("draws arrows from the right edge of the prerequisite", () => {
    expect(arrowPath({ column: 0, row: 0 }, { column: 1, row: 0 })).toMatch(new RegExp(`^M ${TILE.padding + TILE.width} `));
  });
});
