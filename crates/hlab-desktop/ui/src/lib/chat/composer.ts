// What happened to a composer's message, and the command results it comes from.
import type { Result } from "$lib/ipc/live.svelte";

/** `sent` clears the box; `kept` leaves the text for another try. */
export type SubmitOutcome = "sent" | "kept" | { error: string };

/** A command that says whether it sent anything. */
export async function outcomeOf(run: () => Promise<Result<boolean, string>>): Promise<SubmitOutcome> {
  try {
    const result = await run();
    if (result.status === "error") return { error: result.error };
    return result.data ? "sent" : "kept";
  } catch (err) {
    return { error: err instanceof Error ? err.message : String(err) };
  }
}

/** Enter sends, Shift+Enter starts a new line, Ctrl/Cmd+Enter sends too. */
export function isSubmitKey(event: Pick<KeyboardEvent, "key" | "shiftKey" | "isComposing">): boolean {
  return event.key === "Enter" && !event.shiftKey && !event.isComposing;
}

/**
 * Whether a paste may carry an image: the page sees one, or it sees no text at all (the
 * desktop's web view does not always hand clipboard images to the page, so an empty text
 * paste is checked against the system clipboard). A normal text paste stays text.
 */
export function mayPasteImage(types: readonly string[], text: string): boolean {
  return types.some((type) => type.startsWith("image/")) || text.trim() === "";
}

export type HistoryCursor = {
  /** Index into the sent-message history, or `null` while editing the live draft. */
  index: number | null;
  /** Unsent text saved when the researcher first pressed Up into history. */
  draft: string;
};

/**
 * Move through previously sent messages with Up/Down arrows, restoring the unsent draft
 * when stepping back past the newest message. Returns `null` when nothing changes.
 */
export function stepHistory(
  history: readonly string[],
  cursor: HistoryCursor,
  currentText: string,
  direction: "up" | "down",
): { text: string; cursor: HistoryCursor } | null {
  if (history.length === 0) return null;
  if (direction === "up") {
    if (cursor.index === null) {
      const next = history.length - 1;
      return { text: history[next]!, cursor: { index: next, draft: currentText } };
    }
    if (cursor.index === 0) return null;
    const next = cursor.index - 1;
    return { text: history[next]!, cursor: { index: next, draft: cursor.draft } };
  }
  if (cursor.index === null) return null;
  if (cursor.index + 1 >= history.length) {
    return { text: cursor.draft, cursor: { index: null, draft: "" } };
  }
  const next = cursor.index + 1;
  return { text: history[next]!, cursor: { index: next, draft: cursor.draft } };
}

/** Whether the caret is on the first line (so Up should browse history rather than move lines). */
export function caretOnFirstLine(text: string, selectionStart: number, selectionEnd: number): boolean {
  return selectionStart === selectionEnd && !text.slice(0, selectionStart).includes("\n");
}

/** Whether the caret is on the last line (so Down should browse history rather than move lines). */
export function caretOnLastLine(text: string, selectionStart: number, selectionEnd: number): boolean {
  return selectionStart === selectionEnd && !text.slice(selectionEnd).includes("\n");
}
