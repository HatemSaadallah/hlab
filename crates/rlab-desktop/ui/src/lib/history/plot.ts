// When a run chart must be built again and when new numbers are enough. The charts are
// fetched again on every workspace change; rebuilding the plot each time would make it
// flicker and drop the value under the cursor.
import type { MetricChart } from "$lib/ipc/bindings";

/** Up to this many samples, each one is drawn as a dot. */
export const FEW_POINTS = 24;

/** What the plot is built from apart from its numbers: a change here needs a new plot. */
export function plotShape(chart: MetricChart): string {
  const labels = chart.lines.map((line) => line.label).join("\u001f");
  const few = chart.x.length <= FEW_POINTS;
  return [chart.id, chart.xLabel, labels, few ? "dots" : "lines"].join("\u001e");
}

/** Whether two fetches of a chart hold the same numbers. */
export function sameData(a: MetricChart, b: MetricChart): boolean {
  if (a.x.length !== b.x.length || a.lines.length !== b.lines.length) return false;
  if (a.x.some((value, index) => value !== b.x[index])) return false;
  return a.lines.every((line, index) => {
    const other = b.lines[index]!.values;
    return line.values.length === other.length && line.values.every((value, at) => value === other[at]);
  });
}
