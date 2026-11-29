// Money and time as the Hugging Face view shows them.

/** "$0.13", "$2.50", "$140"; "—" when unknown. */
export function dollars(amount: number | null): string {
  if (amount === null || !Number.isFinite(amount)) return "—";
  if (amount >= 100) return `$${Math.round(amount)}`;
  return `$${amount.toFixed(2)}`;
}

/** "3 min", "1 h 12 min" for a job's running time in seconds. */
export function hours(seconds: number): string {
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const rest = minutes % 60;
  return rest === 0 ? `${Math.floor(minutes / 60)} h` : `${Math.floor(minutes / 60)} h ${rest} min`;
}

/** The billing period's end as a date, and how far off it is. */
export function periodEnd(end: number | null, now: number): { date: string; left: string } {
  if (end === null) return { date: "—", left: "" };
  const date = new Date(end * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short" });
  const days = Math.max(0, Math.round((end - now) / 86400));
  return { date, left: days === 0 ? "today" : days === 1 ? "in 1 day" : `in ${days} days` };
}
