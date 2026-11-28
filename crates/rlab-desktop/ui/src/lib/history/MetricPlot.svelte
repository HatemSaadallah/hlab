<script lang="ts">
  // One small chart of a metric over steps: a line per layer, coloured shallow to deep.
  // The legend shows the values under the cursor, or the last values.
  import uPlot from "uplot";
  import "uplot/dist/uPlot.min.css";
  import type { MetricChart } from "$lib/ipc/bindings";
  import { theme } from "$lib/shell/theme.svelte";
  import { ramp, tick, token } from "./colors";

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

  function options(width: number, palette: string[]): uPlot.Options {
    const axis = { stroke: token("muted"), grid: { stroke: token("line"), width: 1 }, ticks: { show: false }, font: "11px Inter Variable, sans-serif" };
    const few = chart.x.length <= 24;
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

  $effect(() => {
    void theme.current;
    const count = chart.lines.length;
    const palette = count === 1 ? [token("accent")] : ramp(token("info"), token("agent"), count);
    colors = palette;
    const data = [chart.x, ...chart.lines.map((line) => line.values)] as uPlot.AlignedData;
    const plot = new uPlot(options(host.clientWidth || 280, palette), data, host);
    const resize = new ResizeObserver(() => {
      if (host.clientWidth > 0) plot.setSize({ width: host.clientWidth, height: HEIGHT });
    });
    resize.observe(host);
    return () => {
      resize.disconnect();
      plot.destroy();
    };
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
