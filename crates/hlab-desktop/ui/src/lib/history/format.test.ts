import { describe, expect, it } from "vitest";
import { ago, clock, dayLabel, exact, iso, logDayLabel, ordinal, span, timeRange } from "./format";

const at = (year: number, month: number, day: number, hour: number, minute = 0) =>
  new Date(year, month - 1, day, hour, minute).getTime() / 1000;

const now = new Date(2026, 10, 28, 21, 0);

describe("times", () => {
  it("shows the wall clock time", () => {
    expect(clock(at(2026, 11, 28, 9, 5))).toBe("09:05");
  });

  it("names today and yesterday and dates the rest", () => {
    expect(dayLabel(at(2026, 11, 28, 1), now)).toBe("Today");
    expect(dayLabel(at(2026, 11, 27, 23), now)).toBe("Yesterday");
    expect(dayLabel(at(2026, 11, 25, 12), now)).toBe("Wed 25 Nov");
  });

  it("reads log days the same way", () => {
    expect(logDayLabel("2026-11-27", now)).toBe("Yesterday");
    expect(logDayLabel("not a day", now)).toBe("not a day");
  });

  it("gives a range, with the day only when it is not today", () => {
    expect(timeRange(at(2026, 11, 28, 20, 31), at(2026, 11, 28, 20, 52), now)).toBe("20:31 – 20:52");
    expect(timeRange(at(2026, 11, 27, 13, 42), at(2026, 11, 28, 20, 40), now)).toBe("Yesterday, 13:42 – Today, 20:40");
    expect(timeRange(at(2026, 11, 28, 9), at(2026, 11, 28, 9), now)).toBe("09:00");
  });
  it("handles missing timestamps cleanly", () => {
    expect(clock(null)).toBe("—");
    expect(exact(null)).toBeUndefined();
    expect(iso(null)).toBeUndefined();
    expect(ago(null)).toBe("—");
    expect(timeRange(null, null, now)).toBe("");
    expect(timeRange(at(2026, 11, 28, 9), null, now)).toBe("09:00");
  });
});

describe("spans", () => {
  it("reads like a person would say it", () => {
    expect(span(45)).toBe("45 s");
    expect(span(92)).toBe("2 min");
    expect(span(92 * 60)).toBe("1 h 32 min");
    expect(span(2 * 3600)).toBe("2 h");
    expect(span(52 * 3600)).toBe("2 d 4 h");
  });

  it("says how long ago", () => {
    expect(ago(1000, 1010)).toBe("just now");
    expect(ago(1000, 1000 + 4 * 60)).toBe("4 min ago");
  });

  it("orders rounds", () => {
    expect([1, 2, 3, 4, 11, 22].map(ordinal)).toEqual(["1st", "2nd", "3rd", "4th", "11th", "22nd"]);
  });
});
