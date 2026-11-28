// What the researcher folded away on the board and the playbook, remembered between runs
// in this window's storage (the studio forgot it on every start).
import { own } from "./own";

const KEY = "rlab.board.folds";

type Folds = {
  /** Major step id → folded. */
  groups: Record<string, boolean>;
  graphFolded: boolean;
  summaryOpen: boolean;
  zoom: number;
};

function load(): Folds {
  const fallback: Folds = { groups: {}, graphFolded: false, summaryOpen: false, zoom: 1 };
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
