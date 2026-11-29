import { beforeEach, describe, expect, it } from "vitest";
import { clearSelection, clickSelects, isSelected, openMenu, selection, selectRange, toggle } from "./selection.svelte";

const click = (mods: Partial<MouseEvent>) => ({ shiftKey: false, ctrlKey: false, metaKey: false, ...mods }) as MouseEvent;

describe("substep selection", () => {
  beforeEach(() => clearSelection());

  it("adds and removes with Ctrl-click and opens nothing", () => {
    expect(clickSelects(click({ ctrlKey: true }), "a", [])).toBe(false);
    expect(clickSelects(click({ metaKey: true }), "b", [])).toBe(false);
    expect(selection.ids).toEqual(["a", "b"]);
    toggle("a");
    expect(selection.ids).toEqual(["b"]);
  });

  it("selects a range in list order with Shift-click", () => {
    toggle("b");
    selectRange("d", ["a", "b", "c", "d", "e"]);
    expect(selection.ids).toEqual(["b", "c", "d"]);
  });

  it("clears the selection on a plain click, which opens the substep", () => {
    toggle("a");
    expect(clickSelects(click({}), "c", [])).toBe(true);
    expect(selection.ids).toEqual([]);
  });

  it("right-click on an unselected substep acts on it alone", () => {
    toggle("a");
    toggle("b");
    openMenu({ preventDefault() {}, clientX: 5, clientY: 6 } as MouseEvent, "c");
    expect(selection.ids).toEqual(["c"]);
    expect(selection.menu).toEqual({ x: 5, y: 6 });
    openMenu({ preventDefault() {}, clientX: 1, clientY: 1 } as MouseEvent, "c");
    expect(isSelected("c")).toBe(true);
  });
});
