// Dark or light, remembered between runs; follows the system until chosen.
export type Theme = "dark" | "light";

const KEY = "hlab.theme";

function system(): Theme {
  return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

export const theme = $state<{ current: Theme }>({ current: "dark" });

export function applyTheme(choice?: Theme) {
  const saved = localStorage.getItem(KEY) as Theme | null;
  theme.current = choice ?? saved ?? system();
  if (choice) localStorage.setItem(KEY, choice);
  document.documentElement.dataset.theme = theme.current;
}

export function toggleTheme() {
  applyTheme(theme.current === "dark" ? "light" : "dark");
}
