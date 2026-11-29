<script lang="ts">
  // The runs Assay started on the selected compute item: running ones (green), then ones
  // whose Slurm job still waits in the queue (yellow), oldest first. Each opens its
  // substep's playbook.
  import { ArrowUpRight, Play } from "@lucide/svelte";
  import { elapsedLabel, exactTime } from "$lib/chat/time";
  import type { RunningRun } from "$lib/ipc/bindings";
  import { clock } from "./clock.svelte";
  import RunCounts from "./RunCounts.svelte";
  import { useTab } from "./tab";

  let { runs }: { runs: RunningRun[] } = $props();
  const tab = useTab();
  const going = $derived(runs.filter((run) => !run.waiting));
  const queued = $derived(runs.filter((run) => run.waiting));
</script>

{#snippet list(title: string, dot: string, verb: string, items: RunningRun[])}
  <div>
    <p class="flex items-center gap-1.5 px-4 pt-2.5 text-[11.5px] font-medium tracking-wide text-faint uppercase">
      <span class="size-2 rounded-full {dot}"></span>{title} · {items.length}
    </p>
    <ul class="divide-y divide-line">
      {#each items as run (`${run.cardId}/${run.run}`)}
        <li class="flex items-center gap-3 px-4 py-2.5">
          <div class="min-w-0 flex-1">
            <button
              type="button"
              class="inline-flex max-w-full items-center gap-0.5 text-left text-[13px] font-medium hover:text-accent"
              title="Open this substep's playbook"
              onclick={() => tab.openCard(run.cardId)}
            >
              <span class="truncate">{run.cardTitle}</span>
              <ArrowUpRight size={12} class="shrink-0" />
            </button>
            <p class="mt-0.5 text-[12px] text-muted">
              <span class="font-mono">{run.run}</span> · {run.kindLabel}{#if run.jobId} · Slurm job <span class="selectable font-mono">{run.jobId}</span>{/if}
            </p>
          </div>
          <span class="shrink-0 text-[12px] text-muted tabular-nums" title="Started {exactTime(run.startedUnix)}">
            {verb} {elapsedLabel(clock.now - run.startedUnix)}
          </span>
        </li>
      {/each}
    </ul>
  </div>
{/snippet}

<section aria-label="Runs here" class="rounded-panel border border-line bg-surface-2/40">
  <header class="flex items-center gap-2 border-b border-line px-4 py-2.5">
    <Play size={14} class="text-accent" />
    <h3 class="text-[13px] font-semibold">Runs here</h3>
    <RunCounts running={going.length} waiting={queued.length} />
  </header>
  {#if runs.length === 0}
    <p class="px-4 py-3 text-[12.5px] text-muted">Nothing Assay started is running or waiting here.</p>
  {:else}
    <div class="pb-1">
      {#if going.length > 0}{@render list("Running", "bg-success", "for", going)}{/if}
      {#if queued.length > 0}{@render list("Waiting in the queue", "bg-warning", "waiting", queued)}{/if}
    </div>
  {/if}
</section>
