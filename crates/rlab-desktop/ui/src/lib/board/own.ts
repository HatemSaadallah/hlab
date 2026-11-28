// Ids come from the researcher's plan, so one may be "constructor" or "toString": read
// plain-object records by own keys only, never through the prototype.
export function own<T>(record: Record<string, T>, key: string): T | undefined {
  return Object.hasOwn(record, key) ? record[key] : undefined;
}
