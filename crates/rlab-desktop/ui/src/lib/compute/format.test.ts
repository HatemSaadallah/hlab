import { describe, expect, it } from "vitest";
import { ago, bytes, count, kaggleTime, width, runSummary } from "./format";

describe("bytes", () => {
  it("uses the largest sensible unit", () => {
    expect(bytes(512)).toBe("512 B");
    expect(bytes(1.5 * 1024 ** 3)).toBe("1.5 GB");
    expect(bytes(250 * 1024 ** 3)).toBe("250 GB");
    expect(bytes(3 * 1024 ** 4)).toBe("3.0 TB");
  });

  it("shows a dash for a figure nobody gave", () => {
    expect(bytes(null)).toBe("—");
  });
});

describe("ago", () => {
  const now = 1_000_000;
  it("reads like speech", () => {
    expect(ago(now - 10, now)).toBe("just now");
    expect(ago(now - 120, now)).toBe("2 min ago");
    expect(ago(now - 3 * 3600, now)).toBe("3 h ago");
    expect(ago(now - 86_400, now)).toBe("1 day ago");
  });

  it("is empty when never checked", () => {
    expect(ago(null, now)).toBe("");
  });
});

describe("kaggleTime", () => {
  it("reads Kaggle's UTC times", () => {
    expect(kaggleTime("2026-11-15 15:12:07")).toBe(Date.UTC(2026, 10, 15, 15, 12, 7) / 1000);
    expect(kaggleTime("not a time")).toBeNull();
  });
});

describe("width and count", () => {
  it("clamps shares and pluralises", () => {
    expect(width(3, 4)).toBe("75%");
    expect(width(9, 4)).toBe("100%");
    expect(width(1, 0)).toBe("0%");
    expect(count(1, "job")).toBe("1 job");
    expect(count(2, "job")).toBe("2 jobs");
  });
});

describe("runSummary", () => {
  it("names running and queued runs, and nothing when none are going", () => {
    expect(runSummary(2, 1)).toBe("2 runs running, 1 run waiting in the queue");
    expect(runSummary(1, 0)).toBe("1 run running");
    expect(runSummary(0, 3)).toBe("3 runs waiting in the queue");
    expect(runSummary(0, 0)).toBeUndefined();
  });
});
