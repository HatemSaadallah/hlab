// The researcher's appearance on the window: the Rust side works out the colours, spacing
// and radius (`AppearanceView.vars`) and sets the window zoom; this applies the variables
// to the document and keeps the top bar's light/dark switch and the preset in step.
import { commands, type AppearanceSetting, type AppearanceView } from "$lib/ipc/bindings";
import type { Result } from "$lib/ipc/live.svelte";
import { applyTheme, theme } from "$lib/shell/theme.svelte";
import "./appearance.css";

export const appearance = $state<{ view: AppearanceView | undefined; error: string | undefined }>({
  view: undefined,
  error: undefined,
});

/** Answers can arrive out of order when keys repeat; only the newest request is shown. */
let asked = 0;

function show(view: AppearanceView) {
  const switching = appearance.view !== undefined && appearance.view.preset !== view.preset;
  appearance.view = view;
  const root = document.documentElement;
  if (switching) root.classList.add("appearance-switching");
  for (const { name, value } of view.vars) root.style.setProperty(name, value);
  const mode = view.light ? "light" : "dark";
  if (theme.current !== mode || root.dataset.theme !== mode) applyTheme(mode);
  if (switching) {
    void root.offsetHeight;
    root.classList.remove("appearance-switching");
  }
}

export async function change(run: () => Promise<Result<AppearanceView, string>>): Promise<void> {
  const ticket = ++asked;
  try {
    const result = await run();
    if (ticket !== asked) return;
    if (result.status === "ok") {
      appearance.error = undefined;
      show(result.data);
    } else {
      appearance.error = result.error;
    }
  } catch (err) {
    if (ticket === asked) appearance.error = err instanceof Error ? err.message : String(err);
  }
}

export const adjust = (setting: AppearanceSetting, steps: number) => change(() => commands.appearanceAdjust(setting, steps));
export const reset = (setting: AppearanceSetting) => change(() => commands.appearanceReset(setting));

/** The top bar's switch changed the theme: follow it with a preset of that kind. */
function watchThemeSwitch(): () => void {
  const observer = new MutationObserver(() => {
    const light = document.documentElement.dataset.theme === "light";
    if (appearance.view && appearance.view.light !== light) {
      void change(() => commands.appearanceFollowTheme(light));
    }
  });
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => observer.disconnect();
}

/** Load the saved appearance. Before anything is saved, keep the theme already showing. */
export async function startAppearance(): Promise<() => void> {
  const shown = theme.current;
  await change(() => commands.appearanceLoad());
  const view = appearance.view;
  if (view && !view.saved && view.light !== (shown === "light")) {
    await change(() => commands.appearanceFollowTheme(shown === "light"));
  }
  return watchThemeSwitch();
}

/** Ctrl+= / Ctrl+- / Ctrl+0 change the text size anywhere in the window. */
export function textSizeShortcut(event: KeyboardEvent): boolean {
  if (!(event.ctrlKey || event.metaKey) || event.altKey) return false;
  if (event.key === "=" || event.key === "+") void adjust("text-size", 1);
  else if (event.key === "-" || event.key === "_") void adjust("text-size", -1);
  else if (event.key === "0") void reset("text-size");
  else return false;
  event.preventDefault();
  return true;
}
