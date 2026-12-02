<script lang="ts">
  // Every run of the selected card, newest first, each with its measurements
  // (docs/ui-inventory.md §15).
  import { MousePointerClick, Play } from "@lucide/svelte";
  import { commands, type RunStatus } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import LoadError from "./LoadError.svelte";
  import { runStatus } from "./look";
  import RunPanel from "./RunPanel.svelte";

  const runs = new Live(() => commands.cardRuns());
  const view = $derived(runs.data);

  /** Runs the researcher opened or closed; the newest is open until they choose. */
  let toggled = $state<Record<string, boolean>>({});
  let shownCard: string | null | undefined;
  $effect(() => {
    const card = view?.cardId;
    if (card === shownCard) return;
    shownCard = card;
    toggled = {};
  });

  const isOpen = (run: string, index: number) => toggled[run] ?? index === 0;

  /** Durations of running runs move on by themselves. */
  let now = $state(Date.now() / 1000);
  $effect(() => {
    const timer = setInterval(() => (now = Date.now() / 1000), 15_000);
    return () => clearInterval(timer);
  });

  const tally = $derived.by(() => {
    const counts: Record<RunStatus, number> = { running: 0, succeeded: 0, failed: 0 };
    for (const run of view?.runs ?? []) counts[run.status] += 1;
    return counts;
  });
  const words: Record<RunStatus, string> = { running: "running", succeeded: "succeeded", failed: "failed" };
</script>

{#if runs.loading}
  <div class="space-y-3 p-5" aria-busy="true">
    <Skeleton class="h-6 w-56" />
    {#each [0, 1] as row (row)}<Skeleton class="h-36 w-full" />{/each}
  </div>
{:else if runs.error && !view}
  <LoadError what="the runs" error={runs.error} onretry={() => runs.refresh()} />
{:else if !view?.cardId}
  <EmptyState icon={MousePointerClick} title="Select a card to see its runs" detail="Each training or evaluation run of a card shows here with its measurements." />
{:else if view.runs.length === 0}
  <EmptyState icon={Play} title="No runs yet" detail="Runs appear here when an agent starts one with hlab run, on this computer or a cluster." />
{:else}
  <div class="flex flex-col gap-3 px-5 pt-4 pb-8">
    <header class="flex flex-wrap items-end gap-x-4 gap-y-1">
      <div class="min-w-0 flex-1">
        <h2 class="truncate text-[15px] font-semibold tracking-tight" title={view.cardTitle}>Runs of {view.cardTitle}</h2>
        <p class="flex flex-wrap items-center gap-x-3 text-[12px] text-muted tabular-nums">
          <span>{view.runs.length} {view.runs.length === 1 ? "run" : "runs"} · newest first</span>
          {#each ["running", "succeeded", "failed"] as const as status (status)}
            {#if tally[status] > 0}
              <span class="flex items-center gap-1.5"><StatusDot tone={runStatus[status].tone} />{tally[status]} {words[status]}</span>
            {/if}
          {/each}
        </p>
      </div>
    </header>
    {#if view.targetsError}
      <p class="rounded-md bg-warning/10 px-3 py-2 text-[12px] text-warning">Connection names could not be read, so runs show the bare target: {view.targetsError}</p>
    {/if}
    {#if runs.error}
      <p role="alert" class="rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">Could not refresh: {runs.error}</p>
    {/if}
    {#each view.runs as run, index (`${view.cardId}:${run.run}`)}
      <RunPanel {run} cardId={view.cardId} {now} open={isOpen(run.run, index)} ontoggle={() => (toggled[run.run] = !isOpen(run.run, index))} />
    {/each}
  </div>
{/if}
