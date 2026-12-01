import { describe, expect, it } from "vitest";
import { caretOnFirstLine, caretOnLastLine, isSubmitKey, mayPasteImage, outcomeOf, stepHistory } from "./composer";

describe("outcomeOf", () => {
  it("clears only when something was sent", async () => {
    expect(await outcomeOf(async () => ({ status: "ok", data: true }))).toBe("sent");
    expect(await outcomeOf(async () => ({ status: "ok", data: false }))).toBe("kept");
    expect(await outcomeOf(async () => ({ status: "error", error: "No slot" }))).toEqual({ error: "No slot" });
  });
});

describe("isSubmitKey", () => {
  it("sends on Enter but not Shift+Enter or while composing", () => {
    expect(isSubmitKey({ key: "Enter", shiftKey: false, isComposing: false })).toBe(true);
    expect(isSubmitKey({ key: "Enter", shiftKey: true, isComposing: false })).toBe(false);
    expect(isSubmitKey({ key: "Enter", shiftKey: false, isComposing: true })).toBe(false);
    expect(isSubmitKey({ key: "a", shiftKey: false, isComposing: false })).toBe(false);
  });
});

describe("mayPasteImage", () => {
  it("looks for an image when the paste has one or no text, and leaves text pastes alone", () => {
    expect(mayPasteImage(["image/png"], "")).toBe(true);
    expect(mayPasteImage(["text/html", "image/png"], "caption")).toBe(true);
    expect(mayPasteImage([], "")).toBe(true);
    expect(mayPasteImage(["text/plain"], "hello")).toBe(false);
  });
});

describe("stepHistory", () => {
  const sent = ["first", "second", "continue"];

  it("steps backward on Up, forward on Down, and restores the unsent draft", () => {
    const step1 = stepHistory(sent, { index: null, draft: "" }, "partial", "up")!;
    expect(step1.text).toBe("continue");
    expect(step1.cursor).toEqual({ index: 2, draft: "partial" });

    const step2 = stepHistory(sent, step1.cursor, step1.text, "up")!;
    expect(step2.text).toBe("second");
    expect(step2.cursor.index).toBe(1);

    const step3 = stepHistory(sent, step2.cursor, step2.text, "up")!;
    expect(step3.text).toBe("first");
    expect(stepHistory(sent, step3.cursor, step3.text, "up")).toBeNull();

    const down1 = stepHistory(sent, step3.cursor, step3.text, "down")!;
    expect(down1.text).toBe("second");

    const down2 = stepHistory(sent, down1.cursor, down1.text, "down")!;
    expect(down2.text).toBe("continue");

    const restored = stepHistory(sent, down2.cursor, down2.text, "down")!;
    expect(restored.text).toBe("partial");
    expect(restored.cursor).toEqual({ index: null, draft: "" });
  });

  it("checks whether the caret sits on the first or last line", () => {
    expect(caretOnFirstLine("hello", 5, 5)).toBe(true);
    expect(caretOnFirstLine("line1\nline2", 3, 3)).toBe(true);
    expect(caretOnFirstLine("line1\nline2", 7, 7)).toBe(false);
    expect(caretOnLastLine("line1\nline2", 7, 7)).toBe(true);
    expect(caretOnLastLine("line1\nline2", 3, 3)).toBe(false);
  });
});
