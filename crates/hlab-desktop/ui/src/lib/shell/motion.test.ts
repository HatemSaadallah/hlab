import { describe, expect, it } from "vitest";
import { shouldPause } from "./motion";

describe("background motion", () => {
  it("pauses animations while the window is hidden or not focused", () => {
    expect(shouldPause(false, true)).toBe(false);
    expect(shouldPause(true, true)).toBe(true);
    expect(shouldPause(false, false)).toBe(true);
  });
});
