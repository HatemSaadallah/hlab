import { describe, expect, it } from "vitest";
import { accept, discard, isDirty, isStale, rebase, start } from "./drafts";

describe("drafts", () => {
  it("keeps what was typed while a save was running as an unsaved edit", () => {
    const sent = "a = 1\n";
    const typedMeanwhile = { ...start("a = 0\n"), value: "a = 1\nb = 2\n" };
    let draft = accept(typedMeanwhile, sent);
    expect(isDirty(draft)).toBe(true);
    draft = rebase(draft, sent);
    expect(draft.value).toBe("a = 1\nb = 2\n");
    expect(isStale(draft)).toBe(false);
  });

  it("is clean when loaded and dirty once edited", () => {
    const draft = start({ model: "opus" });
    expect(isDirty(draft)).toBe(false);
    draft.value.model = "sonnet";
    expect(isDirty(draft)).toBe(true);
  });

  it("takes a fresh read when untouched", () => {
    const draft = rebase(start("a = 1\n"), "a = 2\n");
    expect(draft.value).toBe("a = 2\n");
    expect(isDirty(draft)).toBe(false);
  });

  it("keeps edits through a fresh read and says the file changed under them", () => {
    let draft = start("a = 1\n");
    draft = { ...draft, value: "a = 1\nb = 2\n" };
    draft = rebase(draft, "a = 3\n");
    expect(draft.value).toBe("a = 1\nb = 2\n");
    expect(isStale(draft)).toBe(true);
  });

  it("is not stale when the file did not change", () => {
    let draft = start("a = 1\n");
    draft = rebase({ ...draft, value: "edited" }, "a = 1\n");
    expect(isDirty(draft)).toBe(true);
    expect(isStale(draft)).toBe(false);
  });

  it("is clean after saving, and takes the file's normalised form", () => {
    let draft = start({ model: "opus" });
    draft = accept({ ...draft, value: { model: " sonnet " } }, { model: " sonnet " });
    expect(isDirty(draft)).toBe(false);
    draft = rebase(draft, { model: "sonnet" });
    expect(draft.value.model).toBe("sonnet");
  });

  it("discarding shows what is on disk now", () => {
    let draft = start("old");
    draft = rebase({ ...draft, value: "mine" }, "theirs");
    expect(discard(draft).value).toBe("theirs");
  });

  it("handles reactive proxies when accepting or rebasing", () => {
    const proxied = new Proxy({ model: "opus", maxSessions: 2 }, {});
    const draft = accept(start(proxied), proxied);
    expect(draft.saved).toEqual({ model: "opus", maxSessions: 2 });
    expect(isDirty(draft)).toBe(false);
  });
});
