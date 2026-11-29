// How the Compute tab writes sizes, times and shares. Rust decides what a figure means
// (its tone, its words); these only lay numbers out for reading.
import type { Tone as ComputeTone } from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

/** Bytes as "820 MB", "1.2 GB" or "3.4 TB", in powers of 1024 like `df` and Slurm. */
export function bytes(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  let size = Math.max(0, value);
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  const digits = unit <= 1 || size >= 100 ? 0 : 1;
  return `${size.toFixed(digits)} ${units[unit]}`;
}

/** "just now", "4 min ago", "3 h ago", "2 days ago" for a Unix time in seconds. */
export function ago(at: number | null | undefined, now: number): string {
  if (at == null) return "";
  const seconds = Math.max(0, now - at);
  if (seconds < 45) return "just now";
  if (seconds < 3600) return `${Math.max(1, Math.round(seconds / 60))} min ago`;
  if (seconds < 86_400) return `${Math.round(seconds / 3600)} h ago`;
  const days = Math.round(seconds / 86_400);
  return days === 1 ? "1 day ago" : `${days} days ago`;
}

/** The exact local time, for hovering over a relative one. */
export function exact(at: number | null | undefined): string {
  if (at == null) return "";
  return new Date(at * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** A Kaggle time such as `2026-11-15 15:12:07` (UTC) as Unix seconds. */
export function kaggleTime(text: string): number | null {
  const parsed = Date.parse(`${text.trim().replace(" ", "T")}Z`);
  return Number.isNaN(parsed) ? null : parsed / 1000;
}

/** A share from 0 to 1 as a CSS width. */
export function width(part: number | null | undefined, whole: number | null | undefined): string {
  if (!part || !whole || whole <= 0) return "0%";
  return `${Math.min(100, Math.max(0, (100 * part) / whole))}%`;
}

/** The shared tone a Compute tone is drawn with. */
export const tone: Record<ComputeTone, Tone> = {
  good: "success",
  warn: "warning",
  bad: "danger",
  neutral: "neutral",
  busy: "info",
};

/** "1 job", "3 jobs". */
export function count(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** "2 runs running, 1 run waiting in the queue"; `undefined` when nothing is going. */
export function runSummary(running: number, waiting: number): string | undefined {
  const words = (count: number, what: string) => `${count} ${count === 1 ? "run" : "runs"} ${what}`;
  const parts = [running > 0 ? words(running, "running") : "", waiting > 0 ? words(waiting, "waiting in the queue") : ""];
  const text = parts.filter(Boolean).join(", ");
  return text || undefined;
}
