// How numbers and times read in the settings dialog.

/** "in 3 h 20 min", "in 12 min", "now"; `unixSeconds` in the future. */
export function untilText(unixSeconds: number, nowMs: number = Date.now()): string {
  const minutes = Math.round((unixSeconds * 1000 - nowMs) / 60_000);
  if (minutes <= 0) return "now";
  if (minutes < 60) return `in ${minutes} min`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours >= 48) return `in ${Math.round(hours / 24)} days`;
  return rest === 0 ? `in ${hours} h` : `in ${hours} h ${rest} min`;
}

export function exactTime(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

export function percent(fraction: number): string {
  return `${Math.round(fraction * 100)}%`;
}

/** The tone a usage meter takes: calm, getting close, nearly out. */
export function usageTone(fraction: number): "success" | "warning" | "danger" {
  if (fraction >= 0.95) return "danger";
  if (fraction >= 0.75) return "warning";
  return "success";
}

/** Names joined for a sentence: "Agent", "Agent and Project", "Agent, MCP and Project". */
export function listNames(names: string[]): string {
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
}
