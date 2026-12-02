<script lang="ts">
  // One small chart of a metric over steps: a line per layer, coloured shallow to deep.
  // The legend shows the values under the cursor, or the last values.
  import { untrack } from "svelte";
  import uPlot from "uplot";
  import "uplot/dist/uPlot.min.css";
  import type { MetricChart } from "$lib/ipc/bindings";
  import { theme } from "$lib/shell/theme.svelte";
  import { ramp, tick, token } from "./colors";
  import { FEW_POINTS, plotShape, sameData } from "./plot";

  let { chart }: { chart: MetricChart } = $props();

  let host: HTMLDivElement;
  let hovered = $state<number | null>(null);
  let colors = $state<string[]>([]);

  const HEIGHT = 140;

  function last(values: (number | null)[]): number | null {
    for (let index = values.length - 1; index >= 0; index -= 1) {
      const value = values[index];
      if (value !== null && value !== undefined) return value;
    }
    return null;
  }

  function shown(values: (number | null)[]): string {
    const value = hovered === null ? last(values) : (values[hovered] ?? null);
    return value === null ? "—" : tick(value);
  }

  function options(chart: MetricChart, width: number, palette: string[]): uPlot.Options {
    const axis = { stroke: token("muted"), grid: { stroke: token("line"), width: 1 }, ticks: { show: false }, font: "11px Inter Variable, sans-serif" };
    const few = chart.x.length <= FEW_POINTS;
    return {
      width,
      height: HEIGHT,
      legend: { show: false },
      cursor: { points: { size: 6 }, drag: { x: false, y: false } },
      scales: { x: { time: false } },
      axes: [
        { ...axis, size: 26, values: (_, ticks) => ticks.map(tick) },
        { ...axis, size: 46, values: (_, ticks) => ticks.map(tick) },
      ],
      series: [
        { label: chart.xLabel },
        ...chart.lines.map((line, index) => ({
          label: line.label,
          stroke: palette[index],
          width: 1.5,
          spanGaps: true,
          points: { show: few, size: 4, fill: palette[index] },
        })),
      ],
      hooks: { setCursor: [(plot: uPlot) => (hovered = plot.cursor.idx ?? null)] },
    };
  }

  function aligned(from: MetricChart): uPlot.AlignedData {
    return [from.x, ...from.lines.map((line) => line.values)] as uPlot.AlignedData;
  }

  // Built again only when the lines, the axis or the theme change; new samples go in
  // with setData so the plot does not flicker and the hovered values stay.
  const shape = $derived(plotShape(chart));
  let plot: uPlot | undefined;
  let plotted: MetricChart | undefined;

  $effect(() => {
    void theme.current;
    void shape;
    const built = untrack(() => chart);
    const count = built.lines.length;
    const palette = count === 1 ? [token("accent")] : ramp(token("info"), token("agent"), count);
    colors = palette;
    const made = new uPlot(options(built, host.clientWidth || 280, palette), aligned(built), host);
    plot = made;
    plotted = built;
    const resize = new ResizeObserver(() => {
      if (host.clientWidth > 0) made.setSize({ width: host.clientWidth, height: HEIGHT });
    });
    resize.observe(host);
    return () => {
      resize.disconnect();
      made.destroy();
      plot = undefined;
    };
  });

  $effect(() => {
    const next = chart;
    if (!plot || !plotted || sameData(plotted, next)) return;
    plot.setData(aligned(next));
    plotted = next;
  });
</script>

<figure class="min-w-0 rounded-lg border border-line bg-surface-2/40 p-3">
  <figcaption class="mb-1 flex items-baseline gap-2">
    <span class="truncate text-[12.5px] font-medium" title={chart.id}>{chart.title}</span>
    <span class="text-[11px] text-faint">{chart.group} · by {chart.xLabel}</span>
  </figcaption>
  <div bind:this={host} class="w-full" role="img" aria-label="{chart.title} over {chart.xLabel}"></div>
  <ul class="mt-1.5 flex flex-wrap gap-x-3 gap-y-0.5 text-[11.5px] tabular-nums">
    {#each chart.lines as line, index (line.label)}
      <li class="flex items-center gap-1.5">
        <span class="size-2 rounded-full" style:background={colors[index]}></span>
        <span class="text-muted">{line.label}</span>
        <span>{shown(line.values)}</span>
      </li>
    {/each}
  </ul>
</figure>
