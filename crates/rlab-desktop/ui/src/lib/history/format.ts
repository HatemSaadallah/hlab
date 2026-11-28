// How times and spans read on the history screens. Times arrive as Unix seconds.

const pad = (value: number) => String(value).padStart(2, "0");

function sameDay(a: Date, b: Date): boolean {
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
}

/** "20:44". */
export function clock(at: number | null): string {
  if (at === null) return "—";
  const date = new Date(at * 1000);
  return `${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** "Sat 28 Nov 2026, 20:44:13", for hover text. */
export function exact(at: number | null): string | undefined {
  if (at === null) return undefined;
  const date = new Date(at * 1000);
  const day = date.toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short", year: "numeric" });
  return `${day}, ${clock(at)}:${pad(date.getSeconds())}`;
}

/** ISO-8601 timestamp for `<time datetime=…>`. */
export function iso(at: number | null): string | undefined {
  if (at === null) return undefined;
  return new Date(at * 1000).toISOString();
}

/** "Today", "Yesterday", or "Fri 27 Nov". */
export function dayLabel(at: number, now: Date = new Date()): string {
  const date = new Date(at * 1000);
  if (sameDay(date, now)) return "Today";
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (sameDay(date, yesterday)) return "Yesterday";
  return date.toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short" });
}

/** A log day as written ("2026-11-27") read the same way as `dayLabel`. */
export function logDayLabel(day: string, now: Date = new Date()): string {
  const [year, month, date] = day.split("-").map(Number);
  if (!year || !month || !date) return day;
  return dayLabel(new Date(year, month - 1, date, 12).getTime() / 1000, now);
}

/** "45 s", "3 min", "1 h 32 min", "2 d 4 h". */
export function span(seconds: number): string {
  const total = Math.max(0, Math.round(seconds));
  if (total < 60) return `${total} s`;
  const minutes = Math.round(total / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return minutes % 60 ? `${hours} h ${minutes % 60} min` : `${hours} h`;
  const days = Math.floor(hours / 24);
  return hours % 24 ? `${days} d ${hours % 24} h` : `${days} d`;
}

/** "just now", "4 min ago", "3 h ago", "2 d ago". */
export function ago(at: number | null, now: number = Date.now() / 1000): string {
  if (at === null) return "—";
  const seconds = now - at;
  if (seconds < 45) return "just now";
  return `${span(seconds)} ago`;
}

/** "20:31 – 20:52", with the day in front when it is not today. */
export function timeRange(from: number | null, to: number | null, now: Date = new Date()): string {
  if (from === null && to === null) return "";
  const start = from ?? to!;
  const end = to ?? from!;
  const day = dayLabel(start, now);
  const prefix = day === "Today" ? "" : `${day}, `;
  if (clock(start) === clock(end) && sameDay(new Date(start * 1000), new Date(end * 1000))) return `${prefix}${clock(start)}`;
  const endDay = sameDay(new Date(start * 1000), new Date(end * 1000)) ? "" : `${dayLabel(end, now)}, `;
  return `${prefix}${clock(start)} – ${endDay}${clock(end)}`;
}

/** "1st", "2nd", "3rd", "4th" … for step rounds. */
export function ordinal(value: number): string {
  const tens = value % 100;
  if (tens >= 11 && tens <= 13) return `${value}th`;
  const suffix = { 1: "st", 2: "nd", 3: "rd" }[value % 10] ?? "th";
  return `${value}${suffix}`;
}
