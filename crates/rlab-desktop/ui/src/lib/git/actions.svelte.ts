// The Git tab's own state: the outcome line shown after an action, and which button is
// waiting for its command. Whether a git action is running anywhere comes from Rust
// (`GitOverview.busy`); this only covers the moment between a click and that answer.
import { openUrl } from "@tauri-apps/plugin-opener";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { commands } from "$lib/ipc/bindings";
import type { Result } from "$lib/ipc/live.svelte";
import { splitMessage } from "./format";

export type Message = { text: string; detail?: string; ok: boolean };

export const gitUi = $state({
  message: undefined as Message | undefined,
  /** The button whose command has not answered yet. */
  pending: undefined as string | undefined,
});

let clearing: ReturnType<typeof setTimeout> | undefined;

/** Show an outcome; successes fade after a while, failures stay until dismissed. */
export function say(text: string, ok: boolean) {
  clearTimeout(clearing);
  gitUi.message = { ...splitMessage(text), ok };
  if (ok) clearing = setTimeout(() => (gitUi.message = undefined), 8000);
}

export function dismiss() {
  clearTimeout(clearing);
  gitUi.message = undefined;
}

async function settle<T>(call: () => Promise<Result<T, string>>): Promise<Result<T, string>> {
  try {
    return await call();
  } catch (err) {
    return { status: "error", error: err instanceof Error ? err.message : String(err) };
  }
}

/**
 * Run one git command for button `key`: one at a time, the outcome shown in the message
 * line. Returns whether it worked. `quiet` skips the success line (staging a file).
 */
export async function run<T>(key: string, call: () => Promise<Result<T, string>>, quiet = false): Promise<boolean> {
  if (gitUi.pending) return false;
  gitUi.pending = key;
  try {
    const result = await settle(call);
    if (result.status === "error") {
      say(result.error, false);
      return false;
    }
    if (!quiet && typeof result.data === "string" && result.data) say(result.data, true);
    return true;
  } finally {
    gitUi.pending = undefined;
  }
}

export async function openPage(url: string) {
  try {
    await openUrl(url);
  } catch {
    say(`Could not open the browser. Open ${url} yourself.`, false);
  }
}

export async function copy(text: string, what: string) {
  try {
    await writeText(text);
    say(`Copied ${what}.`, true);
  } catch {
    say(`Could not copy ${what}.`, false);
  }
}

/** Start the browser sign-in: get the one-time code, then open GitHub's page for it. */
export async function startSignIn(onStarted: () => void) {
  const result = await settle(() => commands.gitStartSignIn());
  onStarted();
  if (result.status === "error") {
    say(result.error, false);
    return;
  }
  await openPage(result.data.deviceUrl);
}
