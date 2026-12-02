import { describe, expect, it } from "vitest";
import type { StepEta } from "$lib/ipc/bindings";
import { etaSentence, etaShort, workLeft } from "./eta";

const step = (extra: Partial<StepEta>): StepEta => ({
  minutesLeft: 25,
  finishUnix: null,
  overdue: false,
  source: "its agent's estimate",
  ...extra,
});

describe("step ETA", () => {
  it("says how much work is left in plain units", () => {
    expect(workLeft(0.4)).toBe("under a minute");
    expect(workLeft(25)).toBe("25 min");
    expect(workLeft(70)).toBe("1 h 10 min");
  });

  it("shows when it should be done on a row, nothing when nothing is known, and overdue", () => {
    expect(etaShort(null)).toBeNull();
    expect(etaShort(step({ minutesLeft: null }))).toBeNull();
    expect(etaShort(step({}))).toBe("25 min");
    expect(etaShort(step({ finishUnix: 1_000_000 }))).toMatch(/^~\d/);
    expect(etaShort(step({ overdue: true }))).toBe("overdue");
  });

  it("explains where the estimate comes from in the full sentence", () => {
    expect(etaSentence(step({}))).toBe("About 25 min of work left (its agent's estimate).");
    expect(etaSentence(step({ minutesLeft: null }))).toBe("No estimate yet.");
    expect(etaSentence(step({ finishUnix: 1_000_000 }))).toMatch(/^About 25 min of work left, done around .+ \(its agent's estimate\)\.$/);
  });
});
