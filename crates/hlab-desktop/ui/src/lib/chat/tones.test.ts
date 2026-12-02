import { describe, expect, it } from "vitest";
import { usageTone } from "./tones";

describe("usageTone", () => {
  it("warns from 75% and is critical from 95%", () => {
    expect(usageTone(0.5)).toBe("success");
    expect(usageTone(0.75)).toBe("warning");
    expect(usageTone(0.95)).toBe("danger");
  });
});
