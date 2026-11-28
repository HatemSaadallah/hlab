import { describe, expect, it } from "vitest";
import type { CardRow } from "$lib/ipc/bindings";
import { groupCards, neighbour } from "./cards";

const card = (id: string, status: CardRow["status"], title = id): CardRow => ({
  id,
  title,
  kind: "experiment",
  status,
  step: "work",
  progress: null,
  parent: null,
});

describe("groupCards", () => {
  it("puts cards that need the researcher first and done ones last", () => {
    const groups = groupCards([card("a", "done"), card("b", "needs-you"), card("c", "implement")]);
    expect(groups.map((group) => group.status)).toEqual(["needs-you", "implement", "done"]);
  });

  it("filters by title, id or step, ignoring case", () => {
    const groups = groupCards([card("r1", "plan", "Smoke run"), card("r2", "plan", "Baseline")], "SMOKE");
    expect(groups.flatMap((group) => group.cards.map((c) => c.id))).toEqual(["r1"]);
  });
});

describe("neighbour", () => {
  it("moves through cards in the order shown and stops at the ends", () => {
    const groups = groupCards([card("a", "needs-you"), card("b", "done")]);
    expect(neighbour(groups, "a", 1)).toBe("b");
    expect(neighbour(groups, "b", 1)).toBe("b");
    expect(neighbour(groups, null, 1)).toBe("a");
  });
});
