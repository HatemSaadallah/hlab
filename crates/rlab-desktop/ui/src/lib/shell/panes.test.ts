import { beforeEach, describe, expect, it } from "vitest";
import {
  BOARD_DEFAULT_WIDTH,
  BOARD_MIN_WIDTH,
  CHAT_DEFAULT_WIDTH,
  CHAT_MIN_WIDTH,
  MAIN_MIN_WIDTH,
  RAIL_WIDTH,
  clampPaneWidth,
  effectivePaneWidths,
  loadPanes,
  PANES_STORAGE_KEY,
} from "./panes.svelte";

describe("clampPaneWidth", () => {
  it("keeps width between the minimum and the space left for the inspector", () => {
    expect(clampPaneWidth(100, BOARD_MIN_WIDTH, 1440, 440)).toBe(BOARD_MIN_WIDTH);
    expect(clampPaneWidth(340.6, BOARD_MIN_WIDTH, 1440, 440)).toBe(341);
    expect(clampPaneWidth(900, BOARD_MIN_WIDTH, 1440, 440)).toBe(1440 - 440 - MAIN_MIN_WIDTH);
  });

  it("never drops below min when the window is tight", () => {
    expect(clampPaneWidth(500, CHAT_MIN_WIDTH, 600, 296)).toBe(CHAT_MIN_WIDTH);
  });

  it("only enforces min before the container width is measured", () => {
    expect(clampPaneWidth(520, CHAT_MIN_WIDTH, 0, 296)).toBe(520);
    expect(clampPaneWidth(100, CHAT_MIN_WIDTH, 0, 296)).toBe(CHAT_MIN_WIDTH);
  });
});

describe("effectivePaneWidths", () => {
  it("keeps saved widths unchanged when there is enough room", () => {
    expect(effectivePaneWidths(296, 440, 1440, true, true)).toEqual({
      board: 296,
      chat: 440,
      boardMax: 1440 - 440 - MAIN_MIN_WIDTH,
      chatMax: 1440 - 296 - MAIN_MIN_WIDTH,
    });
  });

  it("shrinks open panels when the window narrows so the inspector keeps its minimum width", () => {
    const fitted = effectivePaneWidths(296, 440, 960, true, true);
    expect(fitted.board + fitted.chat + MAIN_MIN_WIDTH).toBeLessThanOrEqual(960);
    expect(fitted.board).toBeGreaterThanOrEqual(BOARD_MIN_WIDTH);
    expect(fitted.chat).toBeGreaterThanOrEqual(CHAT_MIN_WIDTH);
  });

  it("gives the open panel the space freed by a collapsed opposite panel", () => {
    const fitted = effectivePaneWidths(296, 900, 1200, false, true);
    expect(fitted.chatMax).toBe(1200 - RAIL_WIDTH - MAIN_MIN_WIDTH);
    expect(fitted.chat).toBe(1200 - RAIL_WIDTH - MAIN_MIN_WIDTH);
  });

  it("scales proportionally instead of overflowing on very narrow windows", () => {
    const fitted = effectivePaneWidths(296, 440, 700, true, true);
    expect(fitted.board + fitted.chat + MAIN_MIN_WIDTH).toBeLessThanOrEqual(700);
    expect(fitted.board).toBeGreaterThan(0);
    expect(fitted.chat).toBeGreaterThan(0);
  });
});

describe("loadPanes", () => {
  beforeEach(() => {
    localStorage.removeItem(PANES_STORAGE_KEY);
  });

  it("falls back to default widths when storage is empty or invalid", () => {
    expect(loadPanes()).toEqual({ boardWidth: BOARD_DEFAULT_WIDTH, chatWidth: CHAT_DEFAULT_WIDTH });
    localStorage.setItem(PANES_STORAGE_KEY, "{not-json");
    expect(loadPanes()).toEqual({ boardWidth: BOARD_DEFAULT_WIDTH, chatWidth: CHAT_DEFAULT_WIDTH });
  });

  it("restores valid saved widths and ignores corrupted numbers", () => {
    localStorage.setItem(PANES_STORAGE_KEY, JSON.stringify({ boardWidth: 360, chatWidth: 520 }));
    expect(loadPanes()).toEqual({ boardWidth: 360, chatWidth: 520 });

    localStorage.setItem(PANES_STORAGE_KEY, JSON.stringify({ boardWidth: -10, chatWidth: "wide" }));
    expect(loadPanes()).toEqual({ boardWidth: BOARD_DEFAULT_WIDTH, chatWidth: CHAT_DEFAULT_WIDTH });
  });
});
