// Running the one action an update offers. Rust decides which action it is and whether it
// may run; this only calls the matching command.
import { openUrl } from "@tauri-apps/plugin-opener";
import { commands, type UpdateView } from "$lib/ipc/bindings";

/** Run the view's action; returns what to tell the researcher, or the error. */
export async function runAction(view: UpdateView): Promise<{ text: string; ok: boolean } | undefined> {
  const action = view.action?.action;
  if (!action) return undefined;
  try {
    if (action === "open-page") {
      await openUrl(view.releasePage);
      return undefined;
    }
    if (action === "restart") {
      const result = await commands.updateRestart();
      return result.status === "error" ? { text: result.error, ok: false } : undefined;
    }
    const result = await commands.updateInstall();
    if (result.status === "error") return { text: result.error, ok: false };
    return result.data ? { text: result.data, ok: true } : undefined;
  } catch (err) {
    return { text: err instanceof Error ? err.message : String(err), ok: false };
  }
}
