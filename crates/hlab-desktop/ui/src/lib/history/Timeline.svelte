<script lang="ts">
  // Everything that happened on the selected card, in plain language, grouped by the step it
  // happened in, newest first (docs/ui-inventory.md §14).
  import { History, ListFilter, MousePointerClick } from "@lucide/svelte";
  import { untrack } from "svelte";
  import { commands, type TimelineFilter } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import EventRow from "./EventRow.svelte";
  import FilterChips from "./FilterChips.svelte";
  import { ordinal, timeRange } from "./format";
  import LoadError from "./LoadError.svelte";
  import { timelineFocus } from "./focus.svelte";
  import { emptyFilter } from "./look";

  let filter = $state<TimelineFilter>(untrack(() => timelineFocus.filter) ?? "key");
  let open = $state<string>();
  // Read untracked: the effect below refreshes once per filter change.
  const timeline = new Live(() => commands.timeline(untrack(() => filter)));

  let fetchedFor = untrack(() => filter);
  $effect(() => {
    if (filter === fetchedFor) return;
    fetchedFor = filter;
    void timeline.refresh();
  });

  let shownCard: string | null | undefined;
  $effect(() => {
    const card = timeline.data?.cardId;
    if (card === shownCard) return;
    shownCard = card;
    open = undefined;
  });

  const view = $derived(timeline.data);
  const switching = $derived(view !== undefined && view.filter !== filter);

  // Opened from a playbook step: show its filter, then scroll to its section once drawn.
  let list: HTMLDivElement | undefined = $state();
  $effect(() => {
    const wanted = timelineFocus.filter;
    if (wanted === null) return;
    timelineFocus.filter = null;
    untrack(() => choose(wanted));
  });
  $effect(() => {
    const step = timelineFocus.step;
    if (step === null || !view || view.filter !== filter || !list) return;
    timelineFocus.step = null;
    list.querySelector(`[data-step="${CSS.escape(step)}"]`)?.scrollIntoView({ block: "start" });
  });

  function choose(next: TimelineFilter) {
    filter = next;
    open = undefined;
  }

  function toggle(id: string) {
    open = open === id ? undefined : id;
  }

  /** Up and down move between rows; Escape closes the open one. */
  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && open) {
      open = undefined;
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const rows = [...(event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>("[data-row]")];
    const at = rows.indexOf(document.activeElement as HTMLElement);
    const next = rows[Math.min(rows.length - 1, Math.max(0, at + (event.key === "ArrowDown" ? 1 : -1)))];
    if (!next) return;
    event.preventDefault();
    next.focus();
  }
</script>

{#if timeline.loading}
  <div class="space-y-3 p-5" aria-busy="true">
    <Skeleton class="h-6 w-64" />
    <Skeleton class="h-8 w-full max-w-lg" />
    {#each [0, 1, 2, 3, 4, 5] as row (row)}<Skeleton class="h-10 w-full" />{/each}
  </div>
{:else if timeline.error && !view}
  <LoadError what="the timeline" error={timeline.error} onretry={() => timeline.refresh()} />
{:else if !view?.cardId}
  <EmptyState icon={MousePointerClick} title="Select a card to see its timeline" detail="Everything its agents did, said and decided appears here, step by step." />
{:else if view.events === 0}
  <EmptyState icon={History} title="Nothing has happened on this card yet" detail="Events appear here as soon as an agent starts working on it." />
{:else}
  <div class="flex flex-col gap-4 px-5 pt-4 pb-8">
    <header class="flex flex-wrap items-end justify-between gap-3">
      <div class="min-w-0">
        <h2 class="truncate text-[15px] font-semibold tracking-tight" title={view.cardTitle}>{view.cardTitle}</h2>
        <p class="text-[12px] text-muted tabular-nums">{view.events} recorded events · newest first</p>
      </div>
      <FilterChips label="Show" chips={view.filters} value={filter} onchange={choose} />
    </header>

    {#if timeline.error}
      <p role="alert" class="rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">Could not refresh: {timeline.error}</p>
    {/if}

    {#if view.sections.length === 0}
      <EmptyState icon={ListFilter} title={emptyFilter[view.filter]} detail="Other filters may show more.">
        {#if view.filter !== "everything"}<Button size="sm" onclick={() => choose("everything")}>Show everything</Button>{/if}
      </EmptyState>
    {:else}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div bind:this={list} class="flex flex-col gap-5 transition-opacity duration-150 {switching ? 'opacity-50' : ''}" {onkeydown} aria-busy={switching}>
        {#each view.sections as section (section.id)}
          <section aria-label={section.title} data-step={section.step}>
            <header class="sticky top-0 z-20 -mx-1 mb-1 flex items-baseline gap-2 bg-bg/90 px-1 py-1.5 backdrop-blur">
              <h3 class="text-[12px] font-semibold tracking-wide text-muted uppercase">{section.title}</h3>
              {#if section.round > 1}<span class="text-[11.5px] text-faint">{ordinal(section.round)} time</span>{/if}
              <span class="ml-auto text-[11.5px] text-faint tabular-nums">{timeRange(section.from, section.to)}</span>
            </header>
            <ol class="flex flex-col">
              {#each section.lines as line (line.id)}
                <EventRow {line} open={open === line.id} ontoggle={() => toggle(line.id)} />
              {/each}
            </ol>
          </section>
        {/each}
      </div>
    {/if}
  </div>
{/if}
