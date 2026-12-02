// Resizable side-column widths (the left workflow board and right project chat),
// remembered between runs in this window's storage.
export const PANES_STORAGE_KEY = "hlab.shell.panes";

export const BOARD_MIN_WIDTH = 220;
export const BOARD_DEFAULT_WIDTH = 296;
export const CHAT_MIN_WIDTH = 280;
export const CHAT_DEFAULT_WIDTH = 440;
export const MAIN_MIN_WIDTH = 320;
export const RAIL_WIDTH = 36;

export type Panes = {
  boardWidth: number;
  chatWidth: number;
};

function validWidth(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? Math.round(value) : fallback;
}

/** Clamp a dragged side-panel width between its minimum and the space left for the inspector. */
export function clampPaneWidth(width: number, min: number, available: number, otherWidth: number): number {
  const rounded = Math.round(width);
  if (available <= 0) return Math.max(min, rounded);
  const max = Math.max(min, available - otherWidth - MAIN_MIN_WIDTH);
  return Math.min(Math.max(rounded, min), max);
}

/** Displayed widths for both side panels that keep the centre inspector usable at any window width. */
export function effectivePaneWidths(
  boardWidth: number,
  chatWidth: number,
  available: number,
  boardOpen: boolean,
  chatOpen: boolean,
): { board: number; chat: number; boardMax: number; chatMax: number } {
  const bWanted = Math.max(BOARD_MIN_WIDTH, Math.round(boardWidth));
  const cWanted = Math.max(CHAT_MIN_WIDTH, Math.round(chatWidth));

  if (available <= 0) {
    return { board: bWanted, chat: cWanted, boardMax: bWanted, chatMax: cWanted };
  }

  let board = boardOpen ? bWanted : RAIL_WIDTH;
  let chat = chatOpen ? cWanted : RAIL_WIDTH;
  const budget = Math.max(0, available - MAIN_MIN_WIDTH);

  if (boardOpen && chatOpen) {
    if (board + chat > budget) {
      const minTotal = BOARD_MIN_WIDTH + CHAT_MIN_WIDTH;
      if (budget >= minTotal) {
        const excess = board + chat - budget;
        const bSlack = board - BOARD_MIN_WIDTH;
        const cSlack = chat - CHAT_MIN_WIDTH;
        const totalSlack = bSlack + cSlack;
        const bDrop = totalSlack > 0 ? Math.round((excess * bSlack) / totalSlack) : 0;
        const cDrop = excess - bDrop;
        board = Math.max(BOARD_MIN_WIDTH, board - bDrop);
        chat = Math.max(CHAT_MIN_WIDTH, chat - cDrop);
      } else {
        board = Math.floor((budget * BOARD_MIN_WIDTH) / minTotal);
        chat = budget - board;
      }
    }
  } else if (boardOpen) {
    board = Math.min(board, Math.max(0, budget - RAIL_WIDTH));
  } else if (chatOpen) {
    chat = Math.min(chat, Math.max(0, budget - RAIL_WIDTH));
  }

  const boardMax = Math.max(BOARD_MIN_WIDTH, available - (chatOpen ? chat : RAIL_WIDTH) - MAIN_MIN_WIDTH);
  const chatMax = Math.max(CHAT_MIN_WIDTH, available - (boardOpen ? board : RAIL_WIDTH) - MAIN_MIN_WIDTH);

  return {
    board: boardOpen ? board : bWanted,
    chat: chatOpen ? chat : cWanted,
    boardMax,
    chatMax,
  };
}

export function loadPanes(): Panes {
  const fallback: Panes = { boardWidth: BOARD_DEFAULT_WIDTH, chatWidth: CHAT_DEFAULT_WIDTH };
  try {
    const saved = JSON.parse(localStorage.getItem(PANES_STORAGE_KEY) ?? "null") as Partial<Panes> | null;
    if (!saved || typeof saved !== "object") return fallback;
    return {
      boardWidth: validWidth(saved.boardWidth, BOARD_DEFAULT_WIDTH),
      chatWidth: validWidth(saved.chatWidth, CHAT_DEFAULT_WIDTH),
    };
  } catch {
    return fallback;
  }
}

export const panes = $state<Panes>(loadPanes());

/** Write the current widths; storage may be unavailable, and then they last for this run. */
export function savePanes() {
  try {
    localStorage.setItem(PANES_STORAGE_KEY, JSON.stringify(panes));
  } catch {
    // Resizing still works for this run.
  }
}
