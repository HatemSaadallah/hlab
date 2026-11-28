<script lang="ts">
  import { ChevronDown, Search, SearchX } from "@lucide/svelte";
  import { commands, type Overview } from "$lib/ipc/bindings";
  import { act, type Live } from "$lib/ipc/live.svelte";
  import { cardStatus, stepState } from "$lib/status";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { groupCards, neighbour } from "./cards";

  let { overview }: { overview: Live<Overview> } = $props();

  let query = $state("");
  let folded = $state<Record<string, boolean>>({ done: true, abandoned: true });
  let error = $state<string>();
  const groups = $derived(groupCards(overview.data?.cards ?? [], query));
  const selected = $derived(overview.data?.selectedCard);

  async function select(id: string) {
    error = await act(() => commands.selectCard(id));
    void overview.refresh();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const next = neighbour(groups, selected, event.key === "ArrowDown" ? 1 : -1);
    if (next) void select(next);
  }
</script>

<div class="flex h-full flex-col">
  <div class="p-3 pb-2">
    <label class="flex h-8 items-center gap-2 rounded-lg border border-line bg-surface-2 px-2.5 focus-within:border-accent/60">
      <Search size={14} class="text-faint" />
      <input bind:value={query} placeholder="Find a card" class="min-w-0 flex-1 bg-transparent text-[13px] outline-none placeholder:text-faint" />
    </label>
  </div>

  {#if error}<p class="mx-3 mb-2 rounded-md bg-danger/10 px-2 py-1.5 text-[12px] text-danger">{error}</p>{/if}

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="min-h-0 flex-1 overflow-y-auto px-2 pb-3 outline-none" tabindex="0" role="listbox" aria-label="Cards" {onkeydown}>
    {#if overview.loading}
      <div class="space-y-2 p-1">
        {#each [0, 1, 2, 3] as row (row)}<Skeleton class="h-12 w-full" />{/each}
      </div>
    {:else if overview.error}
      <p class="p-3 text-[12.5px] text-danger">{overview.error}</p>
    {:else if !overview.data?.hasProject}
      <EmptyState title="No rlab project here" detail="Open a folder that has a research/ directory, or create a project with rlab init." />
    {:else if groups.length === 0}
      <EmptyState icon={SearchX} title="No cards match" detail={`Nothing has “${query}” in its title, id or step.`} />
    {:else}
      {#each groups as group (group.status)}
        <section class="mt-1">
          <button
            type="button"
            class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-[11.5px] font-semibold tracking-wide text-faint uppercase hover:text-muted"
            onclick={() => (folded[group.status] = !folded[group.status])}
            aria-expanded={!folded[group.status]}
          >
            <ChevronDown size={13} class="transition-transform {folded[group.status] ? '-rotate-90' : ''}" />
            {group.label}
            <span class="ml-auto font-medium tabular-nums">{group.cards.length}</span>
          </button>
          {#if !folded[group.status]}
            {#each group.cards as card (card.id)}
              {@const tone = card.progress ? stepState[card.progress.current].tone : cardStatus[card.status].tone}
              <button
                type="button"
                role="option"
                aria-selected={card.id === selected}
                class="group relative mb-0.5 flex w-full flex-col gap-1.5 rounded-lg px-2.5 py-2 text-left transition-colors {card.id === selected ? 'bg-surface-3' : 'hover:bg-surface-2'}"
                onclick={() => select(card.id)}
              >
                {#if card.id === selected}<span class="absolute inset-y-2 left-0 w-0.5 rounded-full bg-accent"></span>{/if}
                <span class="flex items-center gap-2">
                  <StatusDot {tone} pulse={card.progress?.current === "active"} />
                  <span class="min-w-0 flex-1 truncate text-[13px] font-medium">{card.title}</span>
                </span>
                <span class="flex items-center gap-2 pl-4 text-[11.5px] text-muted">
                  <span class="truncate">{card.step}</span>
                  {#if card.progress && card.progress.total > 0}
                    <span class="ml-auto flex items-center gap-1.5 tabular-nums">
                      <span class="h-1 w-12 overflow-hidden rounded-full bg-surface-3">
                        <span class="block h-full rounded-full bg-accent" style:width="{(100 * card.progress.done) / card.progress.total}%"></span>
                      </span>
                      {card.progress.done}/{card.progress.total}
                    </span>
                  {/if}
                </span>
              </button>
            {/each}
          {/if}
        </section>
      {/each}
    {/if}
  </div>
</div>
