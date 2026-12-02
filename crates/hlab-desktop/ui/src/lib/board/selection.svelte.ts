// Several substeps selected at once, shared by the board list and the workflow graph.
// Ctrl-click (⌘ on macOS) adds or removes one, Shift-click selects a range in the list,
// Shift-drag on the graph's background selects what the box covers, Esc clears.

export const selection = $state<{
  ids: string[];
  anchor: string | null;
  menu: { x: number; y: number } | null;
  /** The board list's order, for Shift-click ranges. */
  order: string[];
}>({
  ids: [],
  anchor: null,
  menu: null,
  order: [],
});

export function isSelected(id: string): boolean {
  return selection.ids.includes(id);
}

export function clearSelection() {
  selection.ids = [];
  selection.anchor = null;
}

export function setSelection(ids: string[]) {
  selection.ids = [...new Set(ids)];
  selection.anchor = ids.at(-1) ?? null;
}

/** Add or remove one substep. */
export function toggle(id: string) {
  selection.ids = isSelected(id) ? selection.ids.filter((other) => other !== id) : [...selection.ids, id];
  selection.anchor = id;
}

/** Select from the last clicked substep to `id`, in `order` (the list's order). */
export function selectRange(id: string, order: string[]) {
  const from = order.indexOf(selection.anchor ?? id);
  const to = order.indexOf(id);
  if (from < 0 || to < 0) {
    toggle(id);
    return;
  }
  const [start, end] = from < to ? [from, to] : [to, from];
  selection.ids = [...new Set([...selection.ids, ...order.slice(start, end + 1)])];
}

/**
 * Handle a click with its modifier keys. Returns true when the click should open the
 * substep as usual (no modifier); a modified click only changes the selection.
 */
export function clickSelects(event: MouseEvent, id: string, order: string[]): boolean {
  if (event.shiftKey) {
    selectRange(id, order);
    return false;
  }
  if (event.ctrlKey || event.metaKey) {
    toggle(id);
    return false;
  }
  clearSelection();
  return true;
}

/** Open the menu at the pointer, for the selection or (when `id` is not in it) for `id` alone. */
export function openMenu(event: MouseEvent, id: string) {
  event.preventDefault();
  if (!isSelected(id)) setSelection([id]);
  selection.menu = { x: event.clientX, y: event.clientY };
}
