import { describe, expect, it } from "vitest";
import { elapsedLabel, percent, timeLeft } from "./time";

describe("elapsedLabel", () => {
  it("uses the largest sensible units", () => {
    expect(elapsedLabel(45.8)).toBe("45 s");
    expect(elapsedLabel(185)).toBe("3 min 05 s");
    expect(elapsedLabel(3720)).toBe("1 h 02 min");
  });

  it("never goes below zero when clocks disagree", () => {
    expect(elapsedLabel(-3)).toBe("0 s");
  });
});

describe("timeLeft", () => {
  it("counts down in minutes and hours", () => {
    expect(timeLeft(1030, 1000)).toBe("under a minute");
    expect(timeLeft(1000 + 12 * 60, 1000)).toBe("12 min");
    expect(timeLeft(1000 + 200 * 60, 1000)).toBe("3 h 20 min");
    expect(timeLeft(1000 + 120 * 60, 1000)).toBe("2 h");
    expect(timeLeft(900, 1000)).toBe("under a minute");
  });
});

describe("percent", () => {
  it("rounds and clamps a fraction", () => {
    expect(percent(0.624)).toBe("62%");
    expect(percent(1.4)).toBe("100%");
  });
});
