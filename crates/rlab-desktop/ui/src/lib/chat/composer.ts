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
