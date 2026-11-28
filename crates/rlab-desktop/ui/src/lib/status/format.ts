// How the footer writes durations, finish times and usage. Pure, so they are tested.

/** "under a minute", "45 min", "3 h 20 min", "3 h", "2 d 4 h". */
export function formatSpan(minutes: number): string {
  const total = Math.round(Math.max(0, minutes));
  if (total < 1) return "under a minute";
  if (total < 60) return `${total} min`;
  if (total < 1440) {
    const hours = Math.floor(total / 60);
    const rest = total % 60;
    return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`;
  }
  const days = Math.floor(total / 1440);
  const hours = Math.floor((total % 1440) / 60);
  return hours === 0 ? `${days} d` : `${days} d ${hours} h`;
}

const clock: Intl.DateTimeFormatOptions = { hour: "2-digit", minute: "2-digit", hourCycle: "h23" };

function startOfDay(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

/** When something will happen: "18:40" today, "tomorrow 09:10", else "Mon 3 Dec, 09:10". */
export function formatWhen(unixSeconds: number, now: Date = new Date()): string {
  const when = new Date(unixSeconds * 1000);
  const days = Math.round((startOfDay(when) - startOfDay(now)) / 86_400_000);
  const time = when.toLocaleTimeString("en-GB", clock);
  if (days === 0) return time;
  if (days === 1) return `tomorrow ${time}`;
  const day = when.toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short" });
  return `${day}, ${time}`;
}

/** The full local date and time, for hover text. */
export function formatExact(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleString("en-GB", {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
    ...clock,
  });
}

/** A usage fraction (0 to 1) as "42%", or "–" when unknown. */
export function formatPercent(fraction: number | null | undefined): string {
  if (fraction === null || fraction === undefined || Number.isNaN(fraction)) return "–";
  return `${Math.round(Math.min(1, Math.max(0, fraction)) * 100)}%`;
}

/** How full a usage window is, as a tone: calm, getting close, nearly out. */
export function usageLevel(fraction: number | null | undefined): "low" | "high" | "full" {
  if (fraction === null || fraction === undefined) return "low";
  if (fraction >= 0.9) return "full";
  return fraction >= 0.7 ? "high" : "low";
}
