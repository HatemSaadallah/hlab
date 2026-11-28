<script lang="ts">
  // The workflow's title, its summary (cut short with More/Less) and how far it has got.
  import type { BoardWorkflow } from "$lib/ipc/bindings";
  import { folds, saveFolds } from "./folds.svelte";

  let { workflow }: { workflow: BoardWorkflow } = $props();
  const shown = $derived(workflow.summaryPreview && !folds.summaryOpen ? workflow.summaryPreview : workflow.summary);
  const percent = $derived(workflow.total === 0 ? 0 : Math.round((100 * workflow.done) / workflow.total));

  function toggle() {
    folds.summaryOpen = !folds.summaryOpen;
    saveFolds();
  }
</script>

<div class="px-3 pt-1 pb-3">
  <h2 class="text-[14px] leading-snug font-semibold text-balance">{workflow.title}</h2>
  {#if workflow.summary}
    <p class="selectable mt-1 text-[12.5px] leading-relaxed text-muted">
      {shown}
      {#if workflow.summaryPreview}
        <button type="button" class="ml-0.5 font-medium text-accent hover:underline" aria-expanded={folds.summaryOpen} onclick={toggle}>
          {folds.summaryOpen ? "Less" : "More"}
        </button>
      {/if}
    </p>
  {/if}
  <div class="mt-3 flex items-center gap-2.5">
    <div
      class="h-1.5 flex-1 overflow-hidden rounded-full bg-surface-3"
      role="progressbar"
      aria-label="Substeps done"
      aria-valuemin={0}
      aria-valuemax={workflow.total}
      aria-valuenow={workflow.done}
    >
      <div class="h-full rounded-full bg-success transition-[width] duration-500" style:width="{percent}%"></div>
    </div>
    <span class="shrink-0 text-[12px] text-muted tabular-nums">{workflow.done} of {workflow.total} done</span>
  </div>
</div>
