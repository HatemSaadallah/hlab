<script lang="ts">
  // The changes: the researcher's work first, rlab's records (cards, traces, checks) folded
  // below. Clicking a change (or Up/Down, then Enter) shows its diff.
  import { ChevronDown, CircleCheck } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import { commands, type ChangeRow as Change, type RepoView } from "$lib/ipc/bindings";
  import { run } from "./actions.svelte";
  import Card from "./Card.svelte";
  import ChangeRow from "./ChangeRow.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import DiffView from "./DiffView.svelte";
  import { neighbour } from "./format";

  let { repo, working, onchanged }: { repo: RepoView; working: boolean; onchanged: () => void } = $props();

  let selected = $state<string>();
  let recordsOpen = $state(false);
  let discarding = $state<Change>();
  let confirmOpen = $state(false);
  let list: HTMLDivElement | undefined = $state();

  const visible = $derived(recordsOpen ? [...repo.work, ...repo.records] : repo.work);
  const unstaged = $derived(repo.work.filter((change) => !change.staged || change.partlyStaged));

  $effect(() => {
    // A file that has no changes any more (committed, discarded) closes its diff.
    if (selected && ![...repo.work, ...repo.records].some((change) => change.path === selected)) selected = undefined;
  });

  function toggle(path: string) {
    selected = selected === path ? undefined : path;
  }

  async function stage(change: Change) {
    const paths = [change.path];
    await run("stage", () => (change.staged ? commands.gitUnstage(paths) : commands.gitStage(paths)), true);
    onchanged();
  }

  async function stageAll() {
    const everything = unstaged.length > 0;
    const paths = (everything ? unstaged : repo.work).map((change) => change.path);
    await run("stage", () => (everything ? commands.gitStage(paths) : commands.gitUnstage(paths)), true);
    onchanged();
  }

  function askDiscard(change: Change) {
    discarding = change;
    confirmOpen = true;
  }

  async function discard() {
    const path = discarding?.path;
    if (!path) return;
    await run("discard", () => commands.gitDiscard(path));
    onchanged();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const next = neighbour(visible, selected, event.key === "ArrowDown" ? 1 : -1);
    if (!next) return;
    selected = next;
    list?.querySelector<HTMLElement>(`[data-path="${CSS.escape(next)}"]`)?.focus();
  }
</script>

<Card title="Your work" count={repo.work.length} label="Changes">
  {#snippet actions()}
    {#if repo.work.length > 0}
      <button type="button" class="rounded-md px-2 py-1 text-[12px] font-medium text-muted hover:bg-surface-2 hover:text-text disabled:opacity-45" disabled={working} onclick={stageAll}>
        {unstaged.length > 0 ? "Stage all" : "Unstage all"}
      </button>
    {/if}
  {/snippet}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div bind:this={list} {onkeydown} class="-mx-2">
    {#if repo.work.length === 0}
      <p class="flex items-center gap-2 px-2.5 py-2 text-[13px] text-muted">
        <CircleCheck size={15} class="text-success" />Nothing to commit. Your work is all in git.
      </p>
    {/if}
    {#each repo.work as change (change.path)}
      {@render row(change)}
    {/each}

    {#if repo.records.length > 0}
      <button
        type="button"
        class="mt-2 flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left hover:bg-surface-2"
        aria-expanded={recordsOpen}
        onclick={() => (recordsOpen = !recordsOpen)}
      >
        <ChevronDown size={13} class="shrink-0 text-faint transition-transform {recordsOpen ? '' : '-rotate-90'}" />
        <span class="text-[12.5px] font-medium text-muted">rlab records</span>
        <span class="rounded-full bg-surface-3 px-1.5 text-[11px] text-muted tabular-nums">{repo.records.length}</span>
        <span class="min-w-0 truncate text-[12px] text-faint">cards, traces and checks; rlab commits them as substeps finish</span>
      </button>
      {#if recordsOpen}
        <div transition:slide={{ duration: 150 }}>
          {#each repo.records as change (change.path)}
            {@render row(change)}
          {/each}
        </div>
      {/if}
    {/if}
  </div>
</Card>

{#snippet row(change: Change)}
  <ChangeRow
    {change}
    {working}
    selected={selected === change.path}
    onselect={() => toggle(change.path)}
    onstage={() => stage(change)}
    ondiscard={() => askDiscard(change)}
  />
  {#if selected === change.path}
    <div transition:slide={{ duration: 150 }}>
      <DiffView path={change.path} revision={repo} />
    </div>
  {/if}
{/snippet}

<ConfirmDialog
  bind:open={confirmOpen}
  title={discarding?.kind === "untracked" ? "Delete this new file?" : "Throw away these changes?"}
  detail={discarding?.kind === "untracked"
    ? `${discarding.path} has never been committed, so it will be gone for good.`
    : `Your changes to ${discarding?.path ?? "this file"} since the last commit will be lost. This cannot be undone.`}
  confirm={discarding?.kind === "untracked" ? "Delete file" : "Discard changes"}
  onconfirm={discard}
/>
