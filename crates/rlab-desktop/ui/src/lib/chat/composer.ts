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
