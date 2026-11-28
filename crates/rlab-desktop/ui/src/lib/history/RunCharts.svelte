<script lang="ts">
  // Small multiples of everything a run logged more than once, training first.
  import { ChartLine } from "@lucide/svelte";
  import { untrack } from "svelte";
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import MetricPlot from "./MetricPlot.svelte";

  let { cardId, run }: { cardId: string; run: string } = $props();

  const charts = new Live(() => untrack(() => commands.runCharts(cardId, run)));
</script>

{#if charts.loading}
  <div class="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3">
    {#each [0, 1, 2, 3] as tile (tile)}<Skeleton class="h-48 w-full" />{/each}
  </div>
{:else if charts.error}
  <p class="text-[12.5px] text-danger">Could not read this run's measurements: {charts.error}</p>
{:else if !charts.data || charts.data.charts.length === 0}
  <EmptyState icon={ChartLine} title="Nothing to plot yet" detail="Charts appear once a measurement has been logged at least twice." />
{:else}
  <div class="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3">
    {#each charts.data.charts as chart (chart.id)}<MetricPlot {chart} />{/each}
  </div>
{/if}
