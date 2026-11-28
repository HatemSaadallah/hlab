import { describe, expect, it } from "vitest";
import { ramp, tick } from "./colors";

describe("chart colours", () => {
  it("ramps from the first token to the second", () => {
    expect(ramp("#000000", "#ff0000", 3)).toEqual(["rgb(0 0 0)", "rgb(128 0 0)", "rgb(255 0 0)"]);
  });

  it("uses the first colour for a single line", () => {
    expect(ramp("#2dd4bf", "#a78bfa", 1)).toEqual(["#2dd4bf"]);
  });
});

describe("axis ticks", () => {
  it("keeps only the digits that tell ticks apart", () => {
    expect(tick(0)).toBe("0");
    expect(tick(0.00011111)).toBe("1.1e-4");
    expect(tick(2187.9)).toBe("2188");
    expect(tick(3.14159)).toBe("3.14");
  });
});
