// Leaving the window: copying a command, opening a page in the browser.
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";

/** Copy `text`; returns the error to show, if any. */
export async function copy(text: string): Promise<string | undefined> {
  try {
    await writeText(text);
    return undefined;
  } catch (err) {
    return `Could not copy: ${String(err)}`;
  }
}

/** Open `url` in the browser; returns the error to show, if any. */
export async function openLink(url: string): Promise<string | undefined> {
  try {
    await openUrl(url);
    return undefined;
  } catch (err) {
    return `Could not open ${url}: ${String(err)}`;
  }
}
