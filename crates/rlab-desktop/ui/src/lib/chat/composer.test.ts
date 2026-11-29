import { describe, expect, it } from "vitest";
import { isSubmitKey, outcomeOf, mayPasteImage } from "./composer";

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
