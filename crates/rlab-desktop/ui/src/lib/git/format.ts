// How the Git tab writes times, sizes, change letters and messages. Pure, so it is tested
// on its own (format.test.ts).
import type { ChangeKind, ChangeRow, CommitScope } from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** "just now", "4 min ago", "3 h ago", "yesterday", "12 days ago", then the date. */
export function relativeTime(unixSeconds: number | null, nowMs = Date.now()): string {
  if (unixSeconds === null) return "";
  const ago = Math.max(0, Math.round(nowMs / 1000 - unixSeconds));
  if (ago < 45) return "just now";
  if (ago < HOUR) return `${Math.max(1, Math.round(ago / MINUTE))} min ago`;
  if (ago < DAY) return `${Math.round(ago / HOUR)} h ago`;
  if (ago < 2 * DAY) return "yesterday";
  if (ago < 30 * DAY) return `${Math.floor(ago / DAY)} days ago`;
  return new Date(unixSeconds * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
}

/** The full date and time, for the hover text. */
export function exactTime(unixSeconds: number | null): string {
  if (unixSeconds === null) return "";
  return new Date(unixSeconds * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** "820 B", "1.2 MB". */
export function humanSize(bytes: number | null): string {
  if (bytes === null) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const shown = unit === 0 || value >= 100 ? Math.round(value).toString() : value.toFixed(1);
  return `${shown} ${units[unit]}`;
}

/** The commands put a plain sentence first and git's own words after a line break. */
export function splitMessage(text: string): { text: string; detail?: string } {
  const at = text.indexOf("\n");
  if (at < 0) return { text };
  const detail = text.slice(at + 1).trim();
  return detail ? { text: text.slice(0, at), detail } : { text: text.slice(0, at) };
}

export const changeKind: Record<ChangeKind, { letter: string; label: string; tone: Tone }> = {
  untracked: { letter: "U", label: "New file, not tracked yet", tone: "success" },
  added: { letter: "A", label: "Added", tone: "success" },
  modified: { letter: "M", label: "Modified", tone: "warning" },
  renamed: { letter: "R", label: "Renamed", tone: "info" },
  deleted: { letter: "D", label: "Deleted", tone: "danger" },
};

export function commitLabel(scope: CommitScope): string {
  switch (scope.kind) {
    case "nothing":
      return "Commit";
    case "only-records":
      return "Commit";
    case "staged":
      return `Commit ${scope.files} staged`;
    case "everything":
      return scope.records > 0 ? `Commit all ${scope.work} + ${plural(scope.records, "Assay record")}` : `Commit all ${scope.work}`;
  }
}

export function plural(count: number, one: string, many = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** The change after (or before) `path` in the order the rows are shown. */
export function neighbour(rows: ChangeRow[], path: string | undefined, step: 1 | -1): string | undefined {
  if (rows.length === 0) return undefined;
  const at = rows.findIndex((row) => row.path === path);
  if (at < 0) return rows[step === 1 ? 0 : rows.length - 1]?.path;
  const next = Math.min(rows.length - 1, Math.max(0, at + step));
  return rows[next]?.path;
}
