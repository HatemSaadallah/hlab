<script lang="ts">
  // The workflow's title, its revision, its summary (cut short with More/Less), how far
  // it has got, and the way to change it.
  import { GitPullRequestArrow } from "@lucide/svelte";
  import { createUi } from "$lib/create/state.svelte";
  import type { BoardWorkflow } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import { folds, saveFolds } from "./folds.svelte";

  /** `changing`: a change is already being drafted, so the board shows its banner instead. */
  let { workflow, changing = false }: { workflow: BoardWorkflow; changing?: boolean } = $props();
  const shown = $derived(workflow.summaryPreview && !folds.summaryOpen ? workflow.summaryPreview : workflow.summary);
  const percent = $derived(workflow.total === 0 ? 0 : Math.round((100 * workflow.done) / workflow.total));

  function toggle() {
    folds.summaryOpen = !folds.summaryOpen;
    saveFolds();
  }
</script>

<div class="px-3 pt-1 pb-3">
  <h2 class="text-[14px] leading-snug font-semibold text-balance">{workflow.title}</h2>
  {#if workflow.revision > 1}
    <Badge class="mt-1" tone="agent"><span title="Approved changes to this workflow so far: {workflow.revision - 1}">Revision {workflow.revision}</span></Badge>
  {/if}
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
  {#if !changing}
    <Button size="sm" variant="ghost" class="-ml-2.5 mt-2" onclick={() => (createUi.revisionOpen = true)} title="Redo, replace, remove or add substeps, even finished ones">
      <GitPullRequestArrow size={13} />Change the workflow
    </Button>
  {/if}
</div>
