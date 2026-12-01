import { describe, expect, it } from "vitest";
import type { BoardCard, BoardGroup, BoardSubstep, StatusGroup } from "$lib/ipc/bindings";
import { draftingPlan, filterCounts, neighbour, rowOrder, visibleGroups, visibleOthers } from "./board";

const row = (cardId: string, title: string, group: StatusGroup): BoardSubstep => ({
  substepId: cardId,
  cardId,
  title,
  eta: null,
  tokens: null,
  status: "ready",
  statusLabel: "Ready",
  group,
  activity: null,
  backend: null,
});

const groups: BoardGroup[] = [
  { id: "setup", title: "Set up", index: 0, done: 1, substeps: [row("a", "Prepare data", "finished"), row("b", "Pin environment", "active")] },
  { id: "train", title: "Train", index: 1, done: 0, substeps: [row("c", "Train models", "attention")] },
];
const others: BoardCard[] = [{ cardId: "p", title: "Baseline run", role: "prior-task", agent: "none", activity: null }];

describe("visibleGroups", () => {
  it("keeps every group when nothing narrows the list", () => {
    expect(visibleGroups(groups, "", "all").map((group) => group.substeps.length)).toEqual([2, 1]);
  });

  it("drops groups left empty by a search, ignoring case", () => {
    const shown = visibleGroups(groups, "TRAIN", "all");
    expect(shown.map((group) => group.id)).toEqual(["train"]);
  });

  it("filters substeps by their status group", () => {
    const shown = visibleGroups(groups, "", "active");
    expect(shown.flatMap((group) => group.substeps.map((substep) => substep.cardId))).toEqual(["b"]);
  });
});

describe("visibleOthers", () => {
  it("hides earlier tasks under a status filter, since they have no workflow status", () => {
    expect(visibleOthers(others, "", "attention")).toEqual([]);
    expect(visibleOthers(others, "base", "all")).toHaveLength(1);
  });
});

describe("filterCounts", () => {
  it("counts substeps per filter", () => {
    expect(filterCounts(groups)).toEqual({ all: 3, attention: 1, active: 1, upcoming: 0, finished: 1 });
  });
});

describe("moving through the board", () => {
  it("skips folded groups and ends with the other cards", () => {
    expect(rowOrder(groups, { setup: true }, others)).toEqual(["c", "p"]);
  });

  it("stops at the ends and starts from the top without a selection", () => {
    const order = ["a", "b", "c"];
    expect(neighbour(order, "a", 1)).toBe("b");
    expect(neighbour(order, "c", 1)).toBe("c");
    expect(neighbour(order, null, 1)).toBe("a");
    expect(neighbour(order, "gone", -1)).toBe("c");
    expect(neighbour([], "a", 1)).toBeUndefined();
  });
});

describe("draftingPlan", () => {
  it("finds the planner among the other work", () => {
    const planner: BoardCard = { cardId: "f1", title: "Scale LPL", role: "planning", agent: "working", activity: null };
    expect(draftingPlan([...others, planner])).toBe(planner);
  });

  it("is undefined when nothing is being planned", () => {
    expect(draftingPlan(others)).toBeUndefined();
  });
});
