import { describe, expect, it } from "vitest";
import { firstBlank, STARTERS } from "./starters";

describe("firstBlank", () => {
  it("finds the first part to fill in", () => {
    expect(firstBlank("Tune <model> on <data>")).toEqual([5, 12]);
  });

  it("finds nothing in finished text or an unclosed bracket", () => {
    expect(firstBlank("Tune GPT-2 on WikiText")).toBeUndefined();
    expect(firstBlank("a < b")).toBeUndefined();
  });

  it("every starter has something to fill in", () => {
    for (const starter of STARTERS) expect(firstBlank(starter.text)).toBeDefined();
  });
});
