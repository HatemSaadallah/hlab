// Which apps can open files here, read once and shared by every "Open in" button. The
// preferred one changes when the researcher picks another.
import { commands, type FileOpeners, type OpenWith } from "$lib/ipc/bindings";

export const openerLabel: Record<OpenWith, string> = {
  "vs-code": "VS Code",
  cursor: "Cursor",
  "default-app": "Default app",
  folder: "Show in folder",
};

export const openers = $state<{ value: FileOpeners | null; loading: boolean }>({ value: null, loading: false });

/** Read the openers once; later callers reuse the answer. */
export async function loadOpeners(): Promise<void> {
  if (openers.value || openers.loading) return;
  openers.loading = true;
  const result = await commands.fileOpeners();
  openers.loading = false;
  if (result.status === "ok") openers.value = result.data;
}

/** Open `path` with `how`; returns the error to show, if any. */
export async function openFile(path: string, how: OpenWith): Promise<string | undefined> {
  const result = await commands.openFile(path, how);
  if (result.status === "error") return result.error;
  if (openers.value && how !== "folder") openers.value = { ...openers.value, preferred: how };
  return undefined;
}
