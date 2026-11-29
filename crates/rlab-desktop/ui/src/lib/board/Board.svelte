<script lang="ts">
  // The left column: the workflow's major steps and substeps with their live status, then
  // planners and earlier tasks. Arrow keys move the selection; search and the status
  // filter narrow the list.
  import { FolderOpen, GitPullRequestArrow, PanelLeftClose, Search, SearchX, Sparkles, X } from "@lucide/svelte";
  import { tick } from "svelte";
  import { commands } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import Tooltip from "$lib/ui/Tooltip.svelte";
  import { draftingPlan, filterCounts, neighbour, revisingChange, rowOrder, visibleGroups, visibleOthers, type BoardFilter } from "./board";
  import BoardGroups from "./BoardGroups.svelte";
  import FilterChips from "./FilterChips.svelte";
  import { folds } from "./folds.svelte";
  import OtherCardRow from "./OtherCardRow.svelte";
  import SelectionBar from "./SelectionBar.svelte";
  import SelectionMenu from "./SelectionMenu.svelte";
  import { clearSelection, selection } from "./selection.svelte";
  import WorkflowSummary from "./WorkflowSummary.svelte";

  const board = new Live(() => commands.board());

  let query = $state("");
  let filter = $state<BoardFilter>("all");
  let error = $state<string>();
  let list = $state<HTMLElement>();

  const view = $derived(board.data);
  const narrowing = $derived(query.trim() !== "" || filter !== "all");
  const groups = $derived(view?.workflow ? visibleGroups(view.workflow.groups, query, filter) : []);
  const others = $derived(view ? visibleOthers(view.others, query, filter) : []);
  const counts = $derived(filterCounts(view?.workflow?.groups ?? []));
  const order = $derived(rowOrder(groups, narrowing ? {} : folds.groups, others));
  const selected = $derived(view?.selectedCard ?? null);
  const drafting = $derived(view ? draftingPlan(view.others) : undefined);
  const changing = $derived(view ? revisingChange(view.others) : undefined);
  const nothingShown = $derived(narrowing && groups.length === 0 && others.length === 0);

  async function select(cardId: string) {
    error = await act(() => commands.selectCard(cardId));
  }

  // Shift-click selects a range in the order the list shows.
  $effect(() => {
    selection.order = order;
  });

  let done = $state<{ text: string; error: boolean } | null>(null);
  function report(text: string, failed: boolean) {
    done = { text, error: failed };
    setTimeout(() => {
      if (done?.text === text) done = null;
    }, 4000);
  }

  function onwindowkey(event: KeyboardEvent) {
    if (event.key === "Escape" && selection.ids.length > 0 && !selection.menu) clearSelection();
  }

  function rowOf(cardId: string): HTMLElement | null | undefined {
    return list?.querySelector<HTMLElement>(`[data-card="${CSS.escape(cardId)}"]`);
  }

  // A selection made elsewhere (a graph tile, the timeline) scrolls its row into view.
  $effect(() => {
    const id = selected;
    if (!id) return;
    void tick().then(() => rowOf(id)?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  });

  function onkeydown(event: KeyboardEvent) {
    // Move from the focused row: quick key presses run ahead of the selection's round trip.
    const from = (event.target as HTMLElement).closest<HTMLElement>("[data-card]")?.dataset.card ?? selected;
    const moves: Record<string, () => string | undefined> = {
      ArrowDown: () => neighbour(order, from, 1),
      ArrowUp: () => neighbour(order, from, -1),
      Home: () => order[0],
      End: () => order[order.length - 1],
    };
    const move = moves[event.key];
    if (!move || (event.target as HTMLElement).tagName === "INPUT") return;
    event.preventDefault();
    const next = move();
    if (!next) return;
    rowOf(next)?.focus();
    if (next !== selected) void select(next);
  }

  function clear() {
    query = "";
    filter = "all";
  }
</script>

<div class="flex h-full min-h-0 flex-col">
  <header class="flex h-11 shrink-0 items-center gap-2 border-b border-line pr-2 pl-4">
    <h1 class="flex-1 text-[13px] font-semibold tracking-tight">Workflow</h1>
    <Tooltip text="Hide the workflow">
      <button
        type="button"
        class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text"
        aria-label="Hide the workflow"
        onclick={() => (ui.boardOpen = false)}
      >
        <PanelLeftClose size={15} />
      </button>
    </Tooltip>
  </header>

  {#if board.loading}
    <div class="space-y-2.5 p-4" aria-busy="true" aria-label="Loading the workflow">
      <Skeleton class="h-4 w-3/4" />
      <Skeleton class="h-3 w-full" />
      <Skeleton class="mb-4 h-3 w-2/3" />
      {#each [0, 1, 2, 3, 4] as row (row)}<Skeleton class="h-11 w-full" />{/each}
    </div>
  {:else if board.error && !view}
    <div class="m-3 rounded-panel border border-danger/30 bg-danger/10 p-3 text-[12.5px] text-danger" role="alert">
      <p class="font-medium">The workflow could not be read.</p>
      <p class="selectable mt-1 text-danger/90">{board.error}</p>
      <Button size="sm" class="mt-3" onclick={() => board.refresh()}>Try again</Button>
    </div>
  {:else if !view?.hasProject}
    <EmptyState icon={FolderOpen} title="No research project open" detail="Open a project folder, or create a new one from the top bar." />
  {:else}
    <div class="shrink-0 space-y-2 px-3 pt-3 pb-2">
      <label class="flex h-8 items-center gap-2 rounded-lg border border-line bg-surface-2 px-2.5 transition-colors focus-within:border-accent/60">
        <Search size={14} class="shrink-0 text-faint" />
        <input
          bind:value={query}
          placeholder="Find a step"
          aria-label="Find a step"
          class="min-w-0 flex-1 bg-transparent text-[13px] outline-none placeholder:text-faint"
          onkeydown={(event) => event.key === "Escape" && (query = "")}
        />
        {#if query}
          <button type="button" class="text-faint hover:text-text" aria-label="Clear the search" onclick={() => (query = "")}><X size={13} /></button>
        {/if}
      </label>
      {#if view.workflow}<FilterChips value={filter} {counts} onchange={(next) => (filter = next)} />{/if}
    </div>

    {#if error ?? board.error}
      <p class="selectable mx-3 mb-2 rounded-md bg-danger/10 px-2.5 py-1.5 text-[12px] text-danger" role="alert">{error ?? board.error}</p>
    {/if}

    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <nav bind:this={list} class="min-h-0 flex-1 overflow-y-auto px-2 pb-4" aria-label="Workflow steps" {onkeydown}>
      {#if view.workflow}
        {#if !narrowing}<WorkflowSummary workflow={view.workflow} changing={changing !== undefined} />{/if}
        {#if !narrowing && changing}
          <div class="mx-1 mb-3 flex items-start gap-2.5 rounded-panel border border-agent/40 bg-agent/8 px-3 py-2.5" role="region" aria-label="Change being drafted">
            <GitPullRequestArrow size={15} class="mt-0.5 shrink-0 text-agent" />
            <div class="min-w-0 flex-1">
              <p class="text-[12.5px] font-medium">A change to this workflow is being drafted</p>
              <p class="mt-0.5 text-[12px] leading-relaxed text-muted">Substeps that had not started are on hold until you approve or discard it.</p>
              <Button size="sm" variant="primary" class="mt-2" onclick={() => select(changing.cardId)}>Review the change</Button>
            </div>
          </div>
        {/if}
        <BoardGroups {groups} {selected} expandAll={narrowing} onselect={select} />
      {:else if !narrowing && drafting}
        <div class="m-1 mb-3 rounded-panel border border-dashed border-agent/40 bg-agent/5">
          <EmptyState icon={Sparkles} title="A plan is being drafted" detail="The planner is proposing a workflow for “{drafting.title}”. Review it, then approve it to start the work.">
            <Button variant="primary" size="sm" class="mt-2" onclick={() => select(drafting.cardId)}>Review the plan</Button>
          </EmptyState>
        </div>
      {:else if !narrowing}
        <div class="m-1 mb-3 rounded-panel border border-dashed border-line-strong bg-surface-2/60">
          <EmptyState icon={Sparkles} title="No workflow yet" detail="Describe what you want to find out. Assay plans the steps, and agents work through them.">
            <Button variant="primary" size="sm" class="mt-2" onclick={() => (ui.create = "prompt")}>Plan from a prompt</Button>
          </EmptyState>
        </div>
      {/if}

      {#if others.length > 0}
        <h3 class="mt-4 px-3 pb-1 text-[11px] font-semibold tracking-wider text-faint uppercase">Other work</h3>
        <ul>
          {#each others as card (card.cardId)}
            <li><OtherCardRow {card} selected={card.cardId === selected} onselect={select} /></li>
          {/each}
        </ul>
      {/if}

      {#if nothingShown}
        <EmptyState icon={SearchX} title="Nothing matches" detail={query.trim() ? `No step has “${query.trim()}” in its title.` : "No step is in this state right now."}>
          <Button size="sm" class="mt-2" onclick={clear}>Show everything</Button>
        </EmptyState>
      {/if}
    </nav>
    {#if done}
      <p role="status" class="mx-2 mb-1.5 rounded-md px-2.5 py-1.5 text-[12px] {done.error ? 'bg-danger/10 text-danger' : 'bg-surface-2 text-muted'}">{done.text}</p>
    {/if}
    <SelectionBar onresult={report} />
  {/if}
</div>

<SelectionMenu onresult={report} />
<svelte:window onkeydown={onwindowkey} />
