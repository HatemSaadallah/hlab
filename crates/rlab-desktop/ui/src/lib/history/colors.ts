// Chart colours come from the theme tokens, so charts follow dark and light like the rest.

/** The value of a `--rl-*` token on the page, e.g. `token("accent")`. */
export function token(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(`--rl-${name}`).trim();
}

function channels(hex: string): [number, number, number] | undefined {
  const match = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!match) return undefined;
  return [parseInt(match[1]!, 16), parseInt(match[2]!, 16), parseInt(match[3]!, 16)];
}

/** `count` colours from `from` to `to`: shallow layers look like `from`, deep like `to`. */
export function ramp(from: string, to: string, count: number): string[] {
  const start = channels(from);
  const end = channels(to);
  if (!start || !end || count <= 1) return Array.from({ length: Math.max(count, 0) }, () => from);
  return Array.from({ length: count }, (_, index) => {
    const share = index / (count - 1);
    const mixed = start.map((value, channel) => Math.round(value + (end[channel]! - value) * share));
    return `rgb(${mixed.join(" ")})`;
  });
}

/** Axis ticks with as few digits as tell them apart. */
export function tick(value: number): string {
  const size = Math.abs(value);
  if (size === 0) return "0";
  if (size >= 1e5 || size < 1e-3) return value.toExponential(1);
  if (size >= 100) return value.toFixed(0);
  return String(Number(value.toPrecision(3)));
}
