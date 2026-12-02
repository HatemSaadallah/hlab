// Durations and clock times as the researcher reads them. Times arrive as Unix seconds.

/** A running turn's length: "45 s", "3 min 05 s", "1 h 02 min". */
export function elapsedLabel(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  if (whole < 60) return `${whole} s`;
  if (whole < 3600) return `${Math.floor(whole / 60)} min ${pad(whole % 60)} s`;
  return `${Math.floor(whole / 3600)} h ${pad(Math.floor((whole % 3600) / 60))} min`;
}

/** Time left until `until`: "under a minute", "12 min", "3 h 20 min". */
export function timeLeft(until: number, now: number): string {
  const minutes = Math.floor(Math.max(0, until - now) / 60);
  if (minutes < 1) return "under a minute";
  if (minutes < 60) return `${minutes} min`;
  const rest = minutes % 60;
  return rest === 0 ? `${Math.floor(minutes / 60)} h` : `${Math.floor(minutes / 60)} h ${rest} min`;
}

/** "14:05" in the local timezone. */
export function clockTime(unix: number): string {
  return new Date(unix * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

/** The full local date and time, for hover text. */
export function exactTime(unix: number): string {
  return new Date(unix * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
}

/** "62%" for a fraction 0–1. */
export function percent(fraction: number): string {
  return `${Math.round(Math.min(1, Math.max(0, fraction)) * 100)}%`;
}

function pad(value: number): string {
  return String(value).padStart(2, "0");
}
