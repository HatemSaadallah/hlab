// Native file and folder pickers. Cancelling returns nothing; a failing picker throws,
// and callers show "The file picker failed: …".
import { open } from "@tauri-apps/plugin-dialog";

export async function pickFolder(title: string, defaultPath?: string): Promise<string | undefined> {
  const picked = await open({ directory: true, multiple: false, title, defaultPath });
  return typeof picked === "string" ? picked : undefined;
}

export async function pickFiles(title: string): Promise<string[]> {
  const picked = await open({ directory: false, multiple: true, title });
  if (picked === null) return [];
  return Array.isArray(picked) ? picked : [picked];
}

export function pickerError(err: unknown): string {
  return `The file picker failed: ${err instanceof Error ? err.message : String(err)}`;
}
