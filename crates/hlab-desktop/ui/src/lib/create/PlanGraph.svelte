<script lang="ts">
  // The proposed workflow as a graph: substeps in columns by dependency depth, arrows
  // from prerequisites. Clicking a tile selects that substep for a note.
  import { ChevronDown, Workflow } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import type { PlanGraph } from "$lib/ipc/bindings";
  import { toneDot } from "$lib/ui/tone";
  import { arrowPath, canvasSize, majorTone, stepKey, TILE, tileAt, type StepKey } from "./review";

  let { graph, selected, ontoggle }: { graph: PlanGraph; selected: StepKey[]; ontoggle: (key: StepKey) => void } = $props();

  let open = $state(true);
  const size = $derived(canvasSize(graph));
</script>

<section class="rounded-panel border border-line bg-surface">
  <button
    type="button"
    class="flex w-full items-center gap-2 px-4 py-2.5 text-left text-[12.5px] font-medium text-muted hover:text-text"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    <Workflow size={14} />
    Workflow graph
    <span class="text-[12px] font-normal text-faint">Arrows point from a substep to the ones waiting on it</span>
    <ChevronDown size={14} class="ml-auto transition-transform {open ? '' : '-rotate-90'}" />
  </button>
  {#if open}
    <div transition:slide={{ duration: 160 }} class="max-h-[340px] overflow-auto border-t border-line bg-bg/40">
      <div class="relative" style:width="{size.width}px" style:height="{size.height}px">
        <svg class="pointer-events-none absolute inset-0 text-line-strong" width={size.width} height={size.height} aria-hidden="true">
          <defs>
            <marker id="plan-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
              <path d="M 0 0 L 8 4 L 0 8 z" fill="currentColor" />
            </marker>
          </defs>
          {#each graph.edges as edge (`${edge.from}-${edge.to}`)}
            {@const from = graph.nodes[edge.from]}
            {@const to = graph.nodes[edge.to]}
            {#if from && to}
              <path d={arrowPath(from, to)} fill="none" stroke="currentColor" stroke-width="1.5" marker-end="url(#plan-arrow)" />
            {/if}
          {/each}
        </svg>
        {#each graph.nodes as node (node.substepId)}
          {@const at = tileAt(node)}
          {@const key = stepKey("substep", node.substepId)}
          {@const chosen = selected.includes(key)}
          <button
            type="button"
            aria-pressed={chosen}
            title={node.title}
            class="absolute flex items-stretch overflow-hidden rounded-lg border bg-surface-2 text-left shadow-panel transition-[border-color,background] duration-150 hover:border-warning/60 {chosen ? 'border-warning bg-warning/12' : 'border-line'}"
            style:left="{at.x}px"
            style:top="{at.y}px"
            style:width="{TILE.width}px"
            style:height="{TILE.height}px"
            onclick={() => ontoggle(key)}
          >
            <span class="w-1 shrink-0 {toneDot[majorTone(node.major)]}"></span>
            <span class="line-clamp-2 self-center px-2.5 text-[12.5px] leading-snug font-medium">{node.title}</span>
          </button>
        {/each}
      </div>
    </div>
  {/if}
</section>
