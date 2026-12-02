// What the researcher folded away on the board and the playbook, remembered between runs
// in this window's storage (the studio forgot it on every start).
import { own } from "./own";

const KEY = "hlab.board.folds";

type Folds = {
  /** Major step id → folded. */
  groups: Record<string, boolean>;
  graphFolded: boolean;
  summaryOpen: boolean;
  zoom: number;
  /** The graph's height in pixels, set by dragging its bottom edge. */
  graphHeight: number;
};

export const GRAPH_MIN_HEIGHT = 140;
export const GRAPH_DEFAULT_HEIGHT = 460;

/** A graph height kept between the minimum and `max` (the room the window has). */
export function clampGraphHeight(height: number, max: number): number {
  return Math.round(Math.min(Math.max(height, GRAPH_MIN_HEIGHT), Math.max(max, GRAPH_MIN_HEIGHT)));
}

function load(): Folds {
  const fallback: Folds = { groups: {}, graphFolded: false, summaryOpen: false, zoom: 1, graphHeight: GRAPH_DEFAULT_HEIGHT };
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "null") as Partial<Folds> | null;
    return { ...fallback, ...saved };
  } catch {
    return fallback;
  }
}

export const folds = $state<Folds>(load());

/** Write the current folds; storage may be unavailable, and then they last for this run. */
export function saveFolds() {
  try {
    localStorage.setItem(KEY, JSON.stringify(folds));
  } catch {
    // Folding still works for this run.
  }
}

export function toggleGroup(id: string) {
  folds.groups[id] = !own(folds.groups, id);
  saveFolds();
}
