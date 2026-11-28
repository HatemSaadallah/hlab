// UI state the create area's pieces share: the command palette, the one confirmation
// dialog, short messages, and the prompt being written (kept while the page is closed).
import type { Attachment } from "$lib/ipc/bindings";
import { ui } from "$lib/shell/ui.svelte";

export type Confirmation = {
  title: string;
  detail: string;
  confirmLabel: string;
  danger: boolean;
  /** Runs when confirmed; returns an error to show, if any. */
  run: () => Promise<string | undefined>;
};

export type Toast = { id: number; text: string; error: boolean };

export const createUi = $state({
  paletteOpen: false,
  confirmation: undefined as Confirmation | undefined,
  toasts: [] as Toast[],
});

export const draft = $state({ text: "", attachments: [] as Attachment[] });

let nextToast = 0;
const TOAST_MS = 6000;

export function toast(text: string, error = false) {
  const id = (nextToast += 1);
  createUi.toasts = [...createUi.toasts, { id, text, error }];
  setTimeout(() => dismissToast(id), error ? 2 * TOAST_MS : TOAST_MS);
}

export function dismissToast(id: number) {
  createUi.toasts = createUi.toasts.filter((shown) => shown.id !== id);
}

export function confirmFirst(confirmation: Confirmation) {
  createUi.confirmation = confirmation;
}

/** Escape belongs to an open dialog before it closes the page beneath. */
export function dialogOpen(): boolean {
  return createUi.paletteOpen || createUi.confirmation !== undefined || ui.settingsOpen;
}
