import { describe, expect, it } from "vitest";
import { codeSpans } from "./look";

describe("code spans", () => {
  it("splits text on backticks", () => {
    expect(codeSpans("Finished step `work`; handed on")).toEqual([
      { text: "Finished step ", code: false },
      { text: "work", code: true },
      { text: "; handed on", code: false },
    ]);
  });

  it("leaves plain text alone", () => {
    expect(codeSpans("Approved the workflow")).toEqual([{ text: "Approved the workflow", code: false }]);
  });
});
