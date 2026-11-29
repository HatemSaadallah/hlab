// Files picked to go with a message or an answer.
import { open } from "@tauri-apps/plugin-dialog";
import { commands, type ChatAttachment } from "$lib/ipc/bindings";

/** The attachments after the researcher picks more files: unchanged if they pick none. */
export async function pickMore(current: ChatAttachment[]): Promise<ChatAttachment[] | { error: string }> {
  try {
    const picked = await open({ multiple: true, title: "Attach files" });
    if (!picked) return current;
    const paths = [...current.map((file) => file.path), ...(Array.isArray(picked) ? picked : [picked])];
    const described = await commands.describeChatAttachments(paths);
    return described.status === "ok" ? described.data : { error: described.error };
  } catch (err) {
    return { error: `The file picker failed: ${err instanceof Error ? err.message : String(err)}` };
  }
}
