<script lang="ts">
  // How long the workflow has left, what that number assumes, and each unfinished
  // substep's time with where it came from.
  import { CircleCheck, Info, TriangleAlert } from "@lucide/svelte";
  import { commands, type EtaDetails } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { formatExact, formatSpan, formatWhen } from "./format";
  import { standing } from "./tones";

  /** Rows shown before "Show N more". */
  const LISTED = 12;

  const details = new Live(() => commands.etaDetails());
  let showAll = $state(false);

  function shown(data: EtaDetails) {
    return showAll ? data.rows : data.rows.slice(0, LISTED);
  }
</script>

{#if details.data === undefined}
  {#if details.error}
    <p role="alert" class="selectable m-4 rounded-lg bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{details.error}</p>
  {:else}
    <div class="space-y-3 p-4" aria-busy="true">
      <Skeleton class="h-5 w-48" />
      <Skeleton class="h-3 w-full" />
      {#each [0, 1, 2, 3] as row (row)}<Skeleton class="h-9 w-full" />{/each}
    </div>
  {/if}
{:else if details.data.state === "unavailable"}
  <div class="m-4 flex items-start gap-2.5 rounded-lg border border-danger/30 bg-danger/8 px-3 py-2.5 text-[12.5px]">
    <TriangleAlert size={15} class="mt-0.5 shrink-0 text-danger" />
    <div class="min-w-0">
      <p class="font-medium">The ETA could not be worked out</p>
      <p class="selectable text-muted">{details.data.error}</p>
    </div>
  </div>
{:else if details.data.state === "done"}
  <EmptyState icon={CircleCheck} title="Every substep is done" detail="Nothing in the approved workflow is left to run." />
{:else}
  {@const data = details.data}
  <div class="space-y-4 p-4">
    <div>
      <p class="text-[18px] font-semibold tracking-tight tabular-nums">About {formatSpan(data.minutesLeft ?? 0)} left</p>
      {#if data.finishUnix}
        <p class="text-[12.5px] text-muted">
          Done around <time class="font-medium text-text tabular-nums" title={formatExact(data.finishUnix)}>{formatWhen(data.finishUnix)}</time>
        </p>
      {/if}
    </div>

    {#if data.assumptions.length > 0}
      <ul class="space-y-1.5 rounded-lg bg-surface-2 px-3 py-2.5" aria-label="What the ETA assumes">
        {#each data.assumptions as line (line)}
          <li class="flex items-start gap-2 text-[12px] text-muted"><Info size={13} class="mt-0.5 shrink-0 text-faint" />{line}</li>
        {/each}
      </ul>
    {/if}

    <ol class="-mx-1.5 space-y-0.5" aria-label="Unfinished substeps">
      {#each shown(data) as row (row.substep)}
        {@const look = standing[row.standing]}
        {@const detail = row.overdue ? `Past its estimate · ${row.source}` : row.source}
        <li class="flex items-start gap-2.5 rounded-md px-1.5 py-1.5 hover:bg-surface-2">
          <span class="mt-1.5" title={look.label}><StatusDot tone={look.tone} pulse={row.standing === "working"} /></span>
          <div class="min-w-0 flex-1">
            <p class="truncate text-[13px]" title={row.title}>{row.title}</p>
            <p class="truncate text-[12px] {row.overdue ? 'text-warning' : 'text-faint'}" title={detail}>
              {detail}
            </p>
          </div>
          <span class="shrink-0 pt-px text-[12.5px] tabular-nums {row.minutesLeft === null ? 'text-faint' : 'text-text'}">
            {row.minutesLeft === null ? "—" : formatSpan(row.minutesLeft)}
          </span>
        </li>
      {/each}
    </ol>
    {#if data.rows.length > LISTED}
      <button type="button" class="text-[12.5px] font-medium text-accent hover:underline" onclick={() => (showAll = !showAll)}>
        {showAll ? "Show fewer" : `Show ${data.rows.length - LISTED} more`}
      </button>
    {/if}
  </div>
{/if}
