<script lang="ts">
  // The latest key events of one playbook step, shown under the step in the board's
  // Playbook. "Open in Timeline" leads to the full, filterable view.
  import { ArrowRight } from "@lucide/svelte";
  import { untrack } from "svelte";
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { toneText } from "$lib/ui/tone";
  import { clock, exact } from "./format";
  import { focusTimeline } from "./focus.svelte";
  import { eventIcon } from "./look";

  let { cardId, stepId }: { cardId: string; stepId: string } = $props();

  const events = new Live(() => untrack(() => commands.stepEvents(cardId, stepId)));

  let fetchedFor = untrack(() => `${cardId}/${stepId}`);
  $effect(() => {
    const wanted = `${cardId}/${stepId}`;
    if (wanted === fetchedFor) return;
    fetchedFor = wanted;
    void events.refresh();
  });

  // A step with only file reads and tool use opens under Everything, where they show.
  function openTimeline() {
    const quiet = events.data !== undefined && events.data.lines.length === 0 && events.data.hidden > 0;
    focusTimeline(stepId, quiet ? "everything" : "key");
    ui.tab = "timeline";
  }
</script>

<div class="flex flex-col gap-1 text-[12.5px]" data-step-events>
  {#if events.loading}
    {#each [0, 1, 2] as row (row)}<Skeleton class="h-5 w-full" />{/each}
  {:else if events.error && !events.data}
    <p class="text-danger">Could not load this step's events: {events.error}</p>
  {:else if !events.data || events.data.lines.length === 0}
    <p class="text-muted">{events.data?.emptyNote ?? "Nothing recorded for this step yet."}</p>
  {:else}
    <ol class="flex flex-col gap-0.5">
      {#each events.data.lines as line (line.id)}
        {@const Icon = eventIcon[line.kind]}
        <li class="grid grid-cols-[16px_38px_minmax(0,1fr)] items-center gap-2 py-0.5">
          <Icon size={13} class={toneText[line.tone]} />
          <time class="text-[11.5px] text-faint tabular-nums" title={exact(line.at)}>{clock(line.at)}</time>
          <span class="truncate {line.tone === 'danger' ? 'text-danger' : 'text-text'}" title={line.detail ? `${line.title}\n${line.detail}` : line.title}>{line.title}</span>
        </li>
      {/each}
    </ol>
  {/if}
  <button
    type="button"
    class="mt-1 inline-flex items-center gap-1 self-start rounded text-[12px] font-medium text-accent hover:underline"
    onclick={openTimeline}
  >
    {#if events.data && events.data.more > 0}<span>{events.data.more} more ·</span>{/if}
    <span>Open in Timeline</span>
    <ArrowRight size={12} />
  </button>
</div>
