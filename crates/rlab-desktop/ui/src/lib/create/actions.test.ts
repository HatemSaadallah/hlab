import { describe, expect, it } from "vitest";
import { ACTIONS, actionForKey, onceWithin } from "./actions";

const press = (key: string, extra: Partial<KeyboardEvent> = {}) => ({ key, ctrlKey: true, metaKey: false, shiftKey: false, altKey: false, ...extra });

describe("actionForKey", () => {
  it("maps the studio's shortcuts", () => {
    expect(actionForKey(press("n"))).toBe("new-project");
    expect(actionForKey(press("o"))).toBe("open-project");
    expect(actionForKey(press(","))).toBe("settings");
    expect(actionForKey(press("q"))).toBe("quit");
    expect(actionForKey(press("P", { shiftKey: true }))).toBe("new-plan");
    expect(actionForKey(press("k"))).toBe("command-palette");
  });

  it("accepts Cmd as well as Ctrl", () => {
    expect(actionForKey(press("n", { ctrlKey: false, metaKey: true }))).toBe("new-project");
  });

  it("leaves plain typing, Alt chords and the text size keys alone", () => {
    expect(actionForKey(press("n", { ctrlKey: false }))).toBeUndefined();
    expect(actionForKey(press("n", { altKey: true }))).toBeUndefined();
    expect(actionForKey(press("="))).toBeUndefined();
    expect(actionForKey(press("-"))).toBeUndefined();
    expect(actionForKey(press("0"))).toBeUndefined();
    expect(actionForKey(press("N", { shiftKey: true }))).toBeUndefined();
  });
});

describe("onceWithin", () => {
  it("drops the menu/key echo of one press, then accepts the next press", () => {
    const fresh = onceWithin(400);
    expect(fresh("open-project", "key", 1000)).toBe(true);
    expect(fresh("open-project", "menu", 1020)).toBe(false);
    expect(fresh("open-project", "key", 1060)).toBe(true);
    expect(fresh("open-project", "menu", 1080)).toBe(false);
  });

  it("lets two quick presses from the same source through", () => {
    const fresh = onceWithin(400);
    expect(fresh("command-palette", "key", 1000)).toBe(true);
    expect(fresh("command-palette", "key", 1080)).toBe(true);
  });

  it("lets a different action through at once", () => {
    const fresh = onceWithin(400);
    expect(fresh("open-project", "key", 1000)).toBe(true);
    expect(fresh("settings", "menu", 1010)).toBe(true);
  });
});

describe("ACTIONS", () => {
  it("lists every shortcut-bearing action once", () => {
    const ids = ACTIONS.map((action) => action.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of ["new-project", "open-project", "settings", "quit", "new-plan"] as const) {
      expect(ACTIONS.find((action) => action.id === id)?.keys).toBeDefined();
    }
  });
});
