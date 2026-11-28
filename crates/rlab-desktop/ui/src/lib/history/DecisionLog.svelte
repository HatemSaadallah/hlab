<script lang="ts">
  // Everything that shaped the project, by day, newest first: who decided, about which
  // card, and why (docs/ui-inventory.md §19). Refreshes when the workspace changes.
  import { ExternalLink, ScrollText, Search, SearchX, X } from "@lucide/svelte";
  import { untrack } from "svelte";
  import { commands, type DecisionFilter } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import FilterChips from "./FilterChips.svelte";
  import { logDayLabel } from "./format";
  import LoadError from "./LoadError.svelte";
  import { author, codeSpans } from "./look";

  let filter = $state<DecisionFilter>("everything");
  let typed = $state("");
  let query = $state("");
  let error = $state<string>();

  const log = new Live(() => untrack(() => commands.decisionLog(filter, query)));
  const view = $derived(log.data);

  // Searching waits for a pause in typing.
  $effect(() => {
    const text = typed;
    const timer = setTimeout(() => (query = text), 150);
    return () => clearTimeout(timer);
  });

  let fetchedFor = untrack(() => `${filter}\n${query}`);
  $effect(() => {
    const wanted = `${filter}\n${query}`;
    if (wanted === fetchedFor) return;
    fetchedFor = wanted;
    void log.refresh();
  });

  function clear() {
    typed = "";
    query = "";
    filter = "everything";
  }

  async function openFile() {
    error = await act(() => commands.openDecisionLog());
  }
</script>

<div class="flex flex-col gap-4 px-5 pt-4 pb-8">
  <header class="flex flex-wrap items-start gap-3">
    <div class="min-w-0 flex-1">
      <h2 class="text-[15px] font-semibold tracking-tight">Decision log</h2>
      <p class="text-[12px] text-muted">
        <span class="font-mono text-[11.5px]">{view?.path ?? "research/decision-log.md"}</span> · committed with the project · newest first
      </p>
    </div>
    <Button size="sm" disabled={!view?.exists} onclick={openFile} title={view?.exists ? "Open it in your editor" : "The project has no decision log yet"}>
      <ExternalLink size={13} />Open file
    </Button>
  </header>

  <div class="flex flex-wrap items-center gap-2">
    <label class="flex h-8 min-w-56 flex-1 items-center gap-2 rounded-lg border border-line bg-surface-2 px-2.5 focus-within:border-accent/60">
      <Search size={14} class="text-faint" />
      <input
        bind:value={typed}
        placeholder="Search decisions…"
        aria-label="Search the decision log"
        class="min-w-0 flex-1 bg-transparent text-[13px] outline-none placeholder:text-faint"
        onkeydown={(event) => event.key === "Escape" && (typed = "")}
      />
      {#if typed}
        <button type="button" class="grid size-5 place-items-center rounded text-faint hover:text-text" aria-label="Clear the search" onclick={() => (typed = "")}><X size={13} /></button>
      {/if}
    </label>
    {#if view}
      <FilterChips label="Show" chips={view.filters} value={filter} onchange={(next) => (filter = next)} />
    {/if}
  </div>

  {#if error}<p role="alert" class="rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{error}</p>{/if}

  {#if log.loading}
    <div class="space-y-2" aria-busy="true">
      {#each [0, 1, 2, 3, 4] as row (row)}<Skeleton class="h-12 w-full" />{/each}
    </div>
  {:else if log.error && !view}
    <LoadError what="the decision log" error={log.error} onretry={() => log.refresh()} />
  {:else if view && view.total === 0}
    <EmptyState icon={ScrollText} title="Nothing recorded yet" detail="Plans, approvals, checks and decisions appear here as the work happens." />
  {:else if view && view.shown === 0}
    <EmptyState icon={SearchX} title="No entries match" detail={query ? `Nothing here mentions “${query}”.` : "Nothing under this filter yet."}>
      <Button size="sm" onclick={clear}>Show everything</Button>
    </EmptyState>
  {:else if view}
    {#if log.error}<p role="alert" class="rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">Could not refresh: {log.error}</p>{/if}
    <div class="flex flex-col gap-4">
      {#each view.days as day (day.day)}
        <section aria-label={day.day} class="overflow-hidden rounded-panel border border-line bg-surface">
          <header class="flex items-baseline gap-2 border-b border-line bg-surface-2 px-4 py-2">
            <h3 class="text-[12.5px] font-semibold">{logDayLabel(day.day)}</h3>
            <span class="text-[11.5px] text-faint tabular-nums">{day.day} · {day.entries.length} {day.entries.length === 1 ? "entry" : "entries"}</span>
          </header>
          <ol>
            {#each day.entries as entry (entry.id)}
              {@const who = author[entry.author]}
              <li class="grid grid-cols-[44px_56px_minmax(0,1fr)] items-start gap-x-3 border-t border-line px-4 py-2.5 first:border-t-0">
                <time class="pt-0.5 text-[12px] text-faint tabular-nums">{entry.time}</time>
                <span class="pt-px"><Badge tone={who.tone}>{who.label}</Badge></span>
                <div class="selectable min-w-0">
                  {#if entry.task}
                    <p class="truncate text-[11.5px] font-medium text-accent" title={entry.task}>{entry.taskTitle ?? entry.task}</p>
                  {/if}
                  <p class="text-[13px] leading-relaxed break-words">
                    {#each codeSpans(entry.what) as part, index (index)}{#if part.code}<code class="rounded bg-surface-3 px-1 font-mono text-[12px]">{part.text}</code>{:else}{part.text}{/if}{/each}
                  </p>
                  {#if entry.why}<p class="mt-0.5 text-[12.5px] leading-relaxed text-muted">Because {entry.why}</p>{/if}
                </div>
              </li>
            {/each}
          </ol>
        </section>
      {/each}
    </div>
  {/if}
</div>
