// What every part of the Compute tab can ask the tab to do, shared through Svelte context
// so the detail panels need not pass callbacks down by hand.
import { getContext, setContext } from "svelte";
import type { Result } from "$lib/ipc/live.svelte";

export type FlashMessage = { text: string; error: boolean };

export type ComputeTab = {
  /** Show an item of the list (`target:hpc`, `local`, …). */
  select(key: string): void;
  /** Read an item again. */
  refresh(key: string): void;
  /** Say how an action went. */
  flash(text: string, error?: boolean): void;
  /** Run a command; flash its error, or its own text (or `done`) when it worked. */
  run(command: () => Promise<Result<unknown, string>>, done?: string): Promise<boolean>;
  /** Open the add form (`null`) or the edit form of a target. */
  edit(name: string | null): void;
  /** Show a card's playbook. */
  openCard(cardId: string): void;
};

const KEY = Symbol("compute-tab");

export function provideTab(tab: ComputeTab) {
  setContext(KEY, tab);
}

export function useTab(): ComputeTab {
  return getContext<ComputeTab>(KEY);
}
