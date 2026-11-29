import { describe, expect, it } from "vitest";
import { dollars, hours, periodEnd } from "./hf";

describe("Hugging Face figures", () => {
  it("shows money with cents below $100", () => {
    expect(dollars(0.125)).toBe("$0.13");
    expect(dollars(2.5)).toBe("$2.50");
    expect(dollars(140.4)).toBe("$140");
  });

  it("shows running time in minutes, then hours", () => {
    expect(hours(180)).toBe("3 min");
    expect(hours(4320)).toBe("1 h 12 min");
    expect(hours(7200)).toBe("2 h");
  });

  it("says how far the billing period's end is", () => {
    const now = 1_796_000_000;
    expect(periodEnd(now + 86400, now).left).toBe("in 1 day");
    expect(periodEnd(null, now).date).toBe("—");
  });
});
