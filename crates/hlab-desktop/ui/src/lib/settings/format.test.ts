import { describe, expect, it } from "vitest";
import { listNames, percent, untilText, usageTone } from "./format";

describe("untilText", () => {
  const now = 1_000_000 * 1000;
  it("reads minutes, hours and days", () => {
    expect(untilText(1_000_000 + 12 * 60, now)).toBe("in 12 min");
    expect(untilText(1_000_000 + 200 * 60, now)).toBe("in 3 h 20 min");
    expect(untilText(1_000_000 + 120 * 60, now)).toBe("in 2 h");
    expect(untilText(1_000_000 + 72 * 3600, now)).toBe("in 3 days");
  });

  it("says now for a time that has passed", () => {
    expect(untilText(999_000, now)).toBe("now");
  });
});

describe("usage", () => {
  it("rounds to whole percent and warns near the limit", () => {
    expect(percent(0.426)).toBe("43%");
    expect(usageTone(0.5)).toBe("success");
    expect(usageTone(0.8)).toBe("warning");
    expect(usageTone(0.96)).toBe("danger");
  });
});

describe("listNames", () => {
  it("joins names the way a sentence does", () => {
    expect(listNames(["Agent"])).toBe("Agent");
    expect(listNames(["Agent", "Project"])).toBe("Agent and Project");
    expect(listNames(["Agent", "MCP", "Project"])).toBe("Agent, MCP and Project");
  });
});
