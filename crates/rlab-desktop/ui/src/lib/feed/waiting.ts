// Telling waiting questions apart. A request id is unique only within one agent's session:
// AGY numbers its questions from 1 in every session, so two agents (or one agent after a
// restart) can both ask "ask:1".
import type { WaitingQuestionView } from "$lib/ipc/bindings";

/** One question among every agent's. */
export function questionKey(question: Pick<WaitingQuestionView, "card" | "requestId">): string {
  return `${question.card}\u0000${question.requestId}`;
}

/** Forget the questions that no longer wait, so a later one that reuses an id is new. */
export function forgetSettled(keys: Set<string>, waiting: WaitingQuestionView[]): void {
  const still = new Set(waiting.map(questionKey));
  for (const key of [...keys]) {
    if (!still.has(key)) keys.delete(key);
  }
}
