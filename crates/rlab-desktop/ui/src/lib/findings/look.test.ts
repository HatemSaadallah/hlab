import { describe, expect, it } from "vitest";
import type { ClaimView, ExperimentView, HypothesisView } from "$lib/ipc/bindings";
import { evidenceFor, openAtFirst, signedAt, unlinkedClaims } from "./look";

function claim(over: Partial<ClaimView> = {}): ClaimView {
  return {
    cardId: "e1",
    id: "acc",
    measure: "probe_acc · last",
    value: "0.61",
    tolerance: "0.01",
    run: "r4",
    tests: "C4",
    holds: true,
    problem: null,
    files: "unchanged",
    second: null,
    signed: { signedMs: 0, note: null },
    macroText: "\\assayclaim{e1}{acc}",
    ...over,
  };
}

function experiment(claims: ClaimView[], over: Partial<ExperimentView> = {}): ExperimentView {
  return {
    cardId: "e1",
    title: "Ablations",
    status: "In progress",
    plan: null,
    planRequired: false,
    tried: { configs: 1, runs: 3, failed: 0, text: "1 configuration, 3 runs" },
    check: null,
    second: null,
    secondRunning: false,
    secondError: null,
    tests: ["C4"],
    claims,
    problem: null,
    ...over,
  };
}

function hypothesis(id: string, cards: string[]): HypothesisView {
  return {
    id,
    statement: "s",
    supportedIf: null,
    falsifiedIf: null,
    note: null,
    source: "plan.md",
    standing: "in-progress",
    verdicts: [],
    secondVerdicts: [],
    cards,
  };
}

describe("evidence", () => {
  it("gives a hypothesis only the claims that test it", () => {
    const found = experiment([claim(), claim({ id: "other", tests: "C5" })]);
    expect(evidenceFor(found, "C4").map((c) => c.id)).toEqual(["acc"]);
  });

  it("keeps claims naming no known hypothesis under their experiment", () => {
    const found = experiment([claim(), claim({ id: "loose", tests: null }), claim({ id: "typo", tests: "C99" })]);
    expect(unlinkedClaims(found, ["C4"]).map((c) => c.id)).toEqual(["loose", "typo"]);
  });
});

describe("openAtFirst", () => {
  it("opens a hypothesis with an unsigned claim and leaves a settled one closed", () => {
    const settled = experiment([claim()]);
    expect(openAtFirst([hypothesis("C4", ["e1"])], [settled])).toEqual([]);
    const unsigned = experiment([claim({ signed: null })]);
    expect(openAtFirst([hypothesis("C4", ["e1"])], [unsigned])).toEqual(["C4"]);
  });

  it("opens a hypothesis whose experiment's plan review failed", () => {
    const held = experiment([], {
      plan: { number: 1, outcome: "failed", findings: [], current: true, path: "p" },
    });
    expect(openAtFirst([hypothesis("C4", ["e1"])], [held])).toEqual(["C4"]);
  });
});

describe("signedAt", () => {
  it("shows only the time for today", () => {
    const now = new Date(2026, 10, 29, 21, 0);
    expect(signedAt(new Date(2026, 10, 29, 20, 14).getTime(), now)).toBe("20:14");
    expect(signedAt(new Date(2026, 10, 28, 9, 5).getTime(), now)).toBe("28 Nov 09:05");
  });
});
