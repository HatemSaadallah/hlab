import { describe, expect, it } from "vitest";
import { ACTIONS, actionForKey, onceWithin, unavailableReason } from "./actions";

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

describe("unavailableReason", () => {
  const status = { hasProject: true, workflowRunning: true, activeAgents: 2 };

  it("offers abandon only while the workflow still runs", () => {
    expect(unavailableReason("abandon-workflow", status)).toBeUndefined();
    expect(unavailableReason("abandon-workflow", { ...status, workflowRunning: false })).toBe("No workflow running");
  });

  it("offers stop all only while an agent works or waits for a slot", () => {
    expect(unavailableReason("stop-all", status)).toBeUndefined();
    expect(unavailableReason("stop-all", { ...status, activeAgents: 0 })).toBe("No agents running");
  });

  it("offers a change to the workflow only for an approved one, and its review while one is drafted", () => {
    expect(unavailableReason("change-workflow", status)).toBe("No approved workflow");
    const approved = { ...status, workflow: "Reproduce LPL", reviseBlocked: null, revising: null };
    expect(unavailableReason("change-workflow", approved)).toBeUndefined();
    expect(unavailableReason("change-workflow", { ...approved, reviseBlocked: "“Plan” is still being planned." })).toBe("A plan is being drafted");
    expect(unavailableReason("change-workflow", { ...approved, reviseBlocked: "A change is already being drafted", revising: "f0020-change" })).toBeUndefined();
  });

  it("needs a project for project actions but not for the text size", () => {
    const none = { hasProject: false, workflowRunning: false, activeAgents: 0 };
    expect(unavailableReason("new-plan", none)).toBe("Needs an open project");
    expect(unavailableReason("text-larger", none)).toBeUndefined();
  });
});
