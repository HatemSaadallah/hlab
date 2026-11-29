import { describe, expect, it } from "vitest";
import type { ChangeRow } from "$lib/ipc/bindings";
import { commitLabel, humanSize, neighbour, plural, relativeTime, splitMessage } from "./format";

const now = Date.UTC(2026, 10, 28, 12, 0, 0);
const secondsAgo = (seconds: number) => now / 1000 - seconds;

describe("relativeTime", () => {
  it("says how long ago in words", () => {
    expect(relativeTime(secondsAgo(10), now)).toBe("just now");
    expect(relativeTime(secondsAgo(4 * 60), now)).toBe("4 min ago");
    expect(relativeTime(secondsAgo(3 * 3600), now)).toBe("3 h ago");
    expect(relativeTime(secondsAgo(30 * 3600), now)).toBe("yesterday");
    expect(relativeTime(secondsAgo(12 * 86400), now)).toBe("12 days ago");
  });

  it("falls back to the date for old commits and is empty without a time", () => {
    expect(relativeTime(secondsAgo(400 * 86400), now)).toMatch(/2025/);
    expect(relativeTime(null, now)).toBe("");
  });
});

describe("humanSize", () => {
  it("uses the largest unit that keeps the number readable", () => {
    expect(humanSize(820)).toBe("820 B");
    expect(humanSize(1_234_567)).toBe("1.2 MB");
    expect(humanSize(512_000)).toBe("512 KB");
  });
});

describe("splitMessage", () => {
  it("separates the plain sentence from git's own words", () => {
    expect(splitMessage("Could not reach the remote.\ngit fetch: fatal: x")).toEqual({
      text: "Could not reach the remote.",
      detail: "git fetch: fatal: x",
    });
    expect(splitMessage("Committed abc1234.")).toEqual({ text: "Committed abc1234." });
  });
});

describe("commitLabel", () => {
  it("names what the button commits", () => {
    expect(commitLabel({ kind: "staged", files: 2 })).toBe("Commit 2 staged");
    expect(commitLabel({ kind: "everything", work: 5, records: 0, tooLarge: 0 })).toBe("Commit all 5");
    expect(commitLabel({ kind: "everything", work: 5, records: 3, tooLarge: 1 })).toBe("Commit all 5 + 3 Assay records");
    expect(commitLabel({ kind: "everything", work: 2, records: 1, tooLarge: 0 })).toBe("Commit all 2 + 1 Assay record");
    expect(commitLabel({ kind: "only-records", records: 2 })).toBe("Commit");
    expect(commitLabel({ kind: "nothing" })).toBe("Commit");
  });
});

describe("plural", () => {
  it("picks the singular for one", () => {
    expect(plural(1, "file")).toBe("1 file");
    expect(plural(3, "file")).toBe("3 files");
  });
});

describe("neighbour", () => {
  const discard = { title: "Throw away these changes?", detail: "", confirm: "Discard changes" };
  const row = (path: string): ChangeRow => ({ path, file: path, folder: "", kind: "modified", staged: false, partlyStaged: false, original: null, discard });
  const rows = [row("a"), row("b"), row("c")];

  it("moves through the rows and stops at the ends", () => {
    expect(neighbour(rows, "a", 1)).toBe("b");
    expect(neighbour(rows, "c", 1)).toBe("c");
    expect(neighbour(rows, "a", -1)).toBe("a");
  });

  it("starts at the first or last row when nothing is selected", () => {
    expect(neighbour(rows, undefined, 1)).toBe("a");
    expect(neighbour(rows, undefined, -1)).toBe("c");
    expect(neighbour([], undefined, 1)).toBeUndefined();
  });
});
