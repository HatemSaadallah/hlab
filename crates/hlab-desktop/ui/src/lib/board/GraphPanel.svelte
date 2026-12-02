<script lang="ts">
  // The foldable "Workflow graph" section: legend, zoom, Reset layout and the graph.
  import { ChevronRight, RotateCcw, Scan, ZoomIn, ZoomOut } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import { commands, type GraphTile, type WorkflowGraph as Graph } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import { theme } from "$lib/shell/theme.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Tooltip from "$lib/ui/Tooltip.svelte";
  import { clampGraphHeight, folds, saveFolds } from "./folds.svelte";
  import ResizeHandle from "./ResizeHandle.svelte";
  import { clampZoom, fitZoom, MAX_ZOOM, MIN_ZOOM, type Point } from "./graph";
  import { majorColor } from "./substep";
  import WorkflowGraph from "./WorkflowGraph.svelte";

  type Props = { graph: Graph; onchanged: () => void };
  let { graph, onchanged }: Props = $props();

  let error = $state<string>();
  let resetting = $state(false);
  let body = $state<HTMLElement>();

  function setZoom(next: number) {
    folds.zoom = clampZoom(next);
    saveFolds();
  }

  function toggle() {
    folds.graphFolded = !folds.graphFolded;
    saveFolds();
  }

  async function select(tile: GraphTile) {
    if (!tile.cardId) return;
    const cardId = tile.cardId;
    error = await act(() => commands.selectCard(cardId));
  }

  async function move(substepId: string, at: Point) {
    error = await act(() => commands.moveGraphTile(substepId, at.x, at.y));
    onchanged();
  }

  async function reset() {
    resetting = true;
    error = await act(() => commands.resetGraphLayout());
    resetting = false;
    onchanged();
  }

  const zoomButton = "grid size-7 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text disabled:opacity-40";
</script>

<section aria-label="Workflow graph">
  <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
    <button type="button" class="-ml-1 flex items-center gap-1.5 rounded-md px-1 py-0.5 text-[13px] font-semibold hover:bg-surface-2" aria-expanded={!folds.graphFolded} onclick={toggle}>
      <ChevronRight size={14} class="text-faint transition-transform duration-200 {folds.graphFolded ? '' : 'rotate-90'}" />
      Workflow graph
    </button>
    <ul class="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1" aria-label="Major steps">
      {#each graph.majors as major (major.index)}
        <li class="flex items-center gap-1.5 text-[12px] text-muted">
          <span class="size-2.5 rounded-[3px]" style:background={majorColor(major.index, theme.current)}></span>
          {major.title}
        </li>
      {/each}
    </ul>
    {#if !folds.graphFolded}
      <div class="flex items-center gap-1">
        {#if graph.customLayout}
          <Button variant="ghost" size="sm" busy={resetting} onclick={reset}><RotateCcw size={13} />Reset layout</Button>
        {/if}
        <Tooltip text="Zoom out (Ctrl+scroll)">
          <button type="button" class={zoomButton} aria-label="Zoom out" disabled={folds.zoom <= MIN_ZOOM} onclick={() => setZoom(folds.zoom / 1.2)}><ZoomOut size={15} /></button>
        </Tooltip>
        <span class="w-10 text-center text-[12px] text-muted tabular-nums">{Math.round(folds.zoom * 100)}%</span>
        <Tooltip text="Zoom in (Ctrl+scroll)">
          <button type="button" class={zoomButton} aria-label="Zoom in" disabled={folds.zoom >= MAX_ZOOM} onclick={() => setZoom(folds.zoom * 1.2)}><ZoomIn size={15} /></button>
        </Tooltip>
        <Tooltip text="Fit the width">
          <button type="button" class={zoomButton} aria-label="Fit the graph to the width" onclick={() => setZoom(fitZoom(graph.width, body?.clientWidth ?? 0))}><Scan size={15} /></button>
        </Tooltip>
      </div>
    {/if}
  </div>

  {#if !folds.graphFolded}
    <div bind:this={body} class="mt-3" transition:slide={{ duration: 180 }}>
      <WorkflowGraph {graph} zoom={folds.zoom} onzoom={setZoom} onselect={select} onmove={move} height={folds.graphHeight} />
      <ResizeHandle
        label="Graph height"
        value={folds.graphHeight}
        fit={graph.height * folds.zoom + 2}
        onresize={(next) => {
          folds.graphHeight = clampGraphHeight(next, window.innerHeight - 120);
          saveFolds();
        }}
      />
      <p class="mt-1.5 text-[11.5px] text-faint">Click a tile to open its substep. Drag tiles to arrange them; drag the background to look around.</p>
      {#if error}<p class="selectable mt-1.5 text-[12px] text-danger" role="alert">{error}</p>{/if}
    </div>
  {/if}
</section>
