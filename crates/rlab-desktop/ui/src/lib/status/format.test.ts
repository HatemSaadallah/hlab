import { describe, expect, it } from "vitest";
import { formatPercent, formatSpan, formatWhen, usageLevel } from "./format";

describe("formatSpan", () => {
  it("reads naturally at every scale", () => {
    expect(formatSpan(0.2)).toBe("under a minute");
    expect(formatSpan(45)).toBe("45 min");
    expect(formatSpan(200)).toBe("3 h 20 min");
    expect(formatSpan(180)).toBe("3 h");
    expect(formatSpan(3120)).toBe("2 d 4 h");
    expect(formatSpan(2880)).toBe("2 d");
  });

  it("never shows a negative span", () => {
    expect(formatSpan(-5)).toBe("under a minute");
  });
});

describe("formatWhen", () => {
  const now = new Date(2026, 10, 28, 15, 0);
  const unix = (date: Date) => date.getTime() / 1000;

  it("shows only the clock for later today", () => {
    expect(formatWhen(unix(new Date(2026, 10, 28, 18, 40)), now)).toBe("18:40");
  });

  it("says tomorrow for the next day", () => {
    expect(formatWhen(unix(new Date(2026, 10, 29, 9, 10)), now)).toBe("tomorrow 09:10");
  });

  it("names the day further out", () => {
    expect(formatWhen(unix(new Date(2026, 11, 3, 9, 10)), now)).toBe("Thu 3 Dec, 09:10");
  });
});

describe("usage", () => {
  it("writes fractions as whole percentages and unknowns as a dash", () => {
    expect(formatPercent(0.424)).toBe("42%");
    expect(formatPercent(null)).toBe("–");
    expect(formatPercent(1.3)).toBe("100%");
  });

  it("warns as a window fills up", () => {
    expect(usageLevel(0.4)).toBe("low");
    expect(usageLevel(0.75)).toBe("high");
    expect(usageLevel(0.95)).toBe("full");
    expect(usageLevel(null)).toBe("low");
  });
});
