// Edits the dialog holds until the researcher saves them. Each section remembers what it
// last loaded (`saved`), what is on screen (`value`) and what the file holds now
// (`disk`), so saving one section never throws away unsaved edits in another: a section
// with edits keeps them and is marked as changed on disk instead.

export type DraftState<T> = { saved: T; value: T; disk: T };

/** Deep equality for plain JSON data (forms and file text). */
export function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Deep copy for plain JSON data; works on reactive proxies where `structuredClone` throws. */
export function copy<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function start<T>(loaded: T): DraftState<T> {
  return { saved: copy(loaded), value: copy(loaded), disk: copy(loaded) };
}

export function isDirty(draft: DraftState<unknown>): boolean {
  return !same(draft.value, draft.saved);
}

/** The file changed after these edits began; saving them would replace that change. */
export function isStale(draft: DraftState<unknown>): boolean {
  return isDirty(draft) && !same(draft.disk, draft.saved);
}

/** A fresh read from disk: untouched sections take it, edited ones keep their edits. */
export function rebase<T>(draft: DraftState<T>, fresh: T): DraftState<T> {
  if (isDirty(draft)) return { ...draft, disk: copy(fresh) };
  return start(fresh);
}

/** `sent` was written: it is now what the section last saw. What was typed while it was
 *  being saved stays on screen and still counts as an unsaved edit. */
export function accept<T>(draft: DraftState<T>, sent: T): DraftState<T> {
  return { saved: copy(sent), value: draft.value, disk: copy(sent) };
}

/** Drop the edits and show what is on disk. */
export function discard<T>(draft: DraftState<T>): DraftState<T> {
  return start(draft.disk);
}
