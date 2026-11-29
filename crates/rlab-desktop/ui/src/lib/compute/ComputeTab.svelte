<script lang="ts">
  // The Compute tab: every place work can run on the left, the selected one on the right.
  // What is shown, and what has been read, lives in Rust; this only lays it out.
  import { onMount } from "svelte";
  import { commands, type TargetForm } from "$lib/ipc/bindings";
  import { act, Live, type Result } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { holdClock } from "./clock.svelte";
  import ComputeList from "./ComputeList.svelte";
  import RunningHere from "./RunningHere.svelte";
  import Flash from "./Flash.svelte";
  import HuggingFaceDetail from "./HuggingFaceDetail.svelte";
  import KaggleDetail from "./KaggleDetail.svelte";
  import LocalDetail from "./LocalDetail.svelte";
  import { provideTab, type FlashMessage } from "./tab";
  import TargetEditor from "./TargetEditor.svelte";
  import TargetView from "./TargetView.svelte";

  const SELECTED = "rlab.compute.selected";

  const overview = new Live(() => commands.computeOverview());
  const running = new Live(() => commands.computeRunning());
  const runningCounts = $derived(new Map((running.data?.items ?? []).map((item) => [item.key, item])));
  let message = $state<FlashMessage | null>(null);
  let editing = $state<TargetForm | null>(null);
  let choosing = $state<string | null>(null);
  let clearFlash: ReturnType<typeof setTimeout> | undefined;

  const selected = $derived(choosing ?? overview.data?.selected);

  function remembered(): string | null {
    try {
      return localStorage.getItem(SELECTED);
    } catch {
      return null;
    }
  }

  function remember(key: string) {
    try {
      localStorage.setItem(SELECTED, key);
    } catch {
      // Private storage may be off; the tab then opens on the first item.
    }
  }

  function flash(text: string, error = false) {
    message = { text, error };
    clearTimeout(clearFlash);
    if (!error) clearFlash = setTimeout(() => (message = null), 6000);
  }

  async function select(key: string) {
    choosing = key;
    editing = null;
    message = null;
    remember(key);
    const error = await act(() => commands.computeSelect(key));
    if (error) flash(error, true);
    await overview.refresh();
    choosing = null;
  }

  async function run(command: () => Promise<Result<unknown, string>>, done?: string): Promise<boolean> {
    try {
      const result = await command();
      if (result.status === "error") {
        flash(result.error, true);
        return false;
      }
      const said = typeof result.data === "string" ? result.data : done;
      if (said) flash(said);
      void overview.refresh();
      return true;
    } catch (err) {
      flash(err instanceof Error ? err.message : String(err), true);
      return false;
    }
  }

  async function edit(name: string | null) {
    const result = await commands.computeTargetForm(name);
    if (result.status === "error") flash(result.error, true);
    else {
      message = null;
      editing = result.data;
    }
  }

  provideTab({
    select: (key) => void select(key),
    refresh: (key) => void run(() => commands.computeRefresh(key)),
    flash,
    run,
    edit: (name) => void edit(name),
    openCard: (cardId) => {
      void act(() => commands.selectCard(cardId));
      ui.tab = "playbook";
    },
  });

  onMount(() => {
    const release = holdClock();
    void act(() => commands.computeSelect(remembered())).then(() => overview.refresh());
    return () => {
      release();
      clearTimeout(clearFlash);
    };
  });

  async function saved(key: string, text: string) {
    editing = null;
    remember(key);
    flash(text);
    await overview.refresh();
  }
</script>

<div class="flex h-full min-h-0">
  <aside class="flex w-[228px] shrink-0 flex-col border-r border-line bg-surface/40">
    <ComputeList data={overview.data} loading={overview.loading} {selected} adding={editing !== null && editing.editing === null} running={runningCounts} />
  </aside>

  <section class="min-w-0 flex-1 overflow-y-auto" aria-label="Compute detail">
    <div class="mx-auto flex max-w-[1100px] flex-col gap-4 p-5 @container">
      <Flash {message} ondismiss={() => (message = null)} />
      {#if editing}
        <TargetEditor
          bind:form={editing}
          personalFile={overview.data?.personalFile ?? null}
          projectFile={overview.data?.projectFile ?? "research/targets.toml"}
          onsaved={saved}
          oncancel={() => (editing = null)}
        />
      {:else if overview.loading && !overview.data}
        <div class="space-y-3">
          <Skeleton class="h-9 w-64" />
          <div class="grid grid-cols-2 gap-3"><Skeleton class="h-28" /><Skeleton class="h-28" /></div>
          <Skeleton class="h-40" />
        </div>
      {:else if overview.error && !overview.data}
        <div role="alert" class="rounded-panel border border-danger/30 bg-danger/5 p-5">
          <p class="text-[13.5px] font-medium text-danger">The Compute tab could not load</p>
          <p class="selectable mt-1 text-[12.5px] text-muted">{overview.error}</p>
          <Button class="mt-3" size="sm" onclick={() => overview.refresh()}>Try again</Button>
        </div>
      {:else if overview.data}
        {@const detail = overview.data.detail}
        {#if detail.target || detail.local || (detail.huggingFace && runningCounts.has(overview.data.selected))}
          <RunningHere runs={runningCounts.get(overview.data.selected)?.runs ?? []} />
        {/if}
        {#if detail.target}
          <TargetView target={detail.target} />
        {:else if detail.local}
          <LocalDetail detail={detail.local} />
        {:else if detail.kaggle}
          <KaggleDetail detail={detail.kaggle} />
        {:else if detail.huggingFace}
          <HuggingFaceDetail detail={detail.huggingFace} />
        {/if}
      {/if}
    </div>
  </section>
</div>
