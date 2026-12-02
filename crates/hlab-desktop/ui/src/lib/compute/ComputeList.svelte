<script lang="ts">
  // Every place work can run, with a one-line status each. Arrow keys move the selection.
  import { Boxes, CirclePlus, FileWarning, Laptop, NotebookPen, Package, Server } from "@lucide/svelte";
  import type { Component } from "svelte";
  import type { ComputeOverview, ItemKind, ItemRuns, ListItem } from "$lib/ipc/bindings";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { toneText } from "$lib/ui/tone";
  import { tone } from "./format";
  import RunCounts from "./RunCounts.svelte";
  import { useTab } from "./tab";

  type Props = {
    data: ComputeOverview | undefined;
    loading: boolean;
    selected: string | undefined;
    adding: boolean;
    /** The runs going on each item, by item key. */
    running: Map<string, ItemRuns>;
  };
  let { data, loading, selected, adding, running }: Props = $props();
  const tab = useTab();

  const icons: Record<ItemKind, Component> = { slurm: Boxes, ssh: Server, local: Laptop, kaggle: NotebookPen, "hugging-face": Package };
  const items = $derived(data?.items ?? []);
  const remote = $derived(items.filter((item) => item.kind === "slurm" || item.kind === "ssh"));
  const here = $derived(items.filter((item) => item.kind === "local"));
  const hubs = $derived(items.filter((item) => item.kind === "kaggle" || item.kind === "hugging-face"));

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const at = items.findIndex((item) => item.key === selected);
    const next = items[Math.min(items.length - 1, Math.max(0, at + (event.key === "ArrowDown" ? 1 : -1)))];
    if (next && next.key !== selected) {
      tab.select(next.key);
      document.getElementById(`compute-item-${next.key}`)?.focus();
    }
  }
</script>

{#snippet row(item: ListItem)}
  {@const Icon = icons[item.kind]}
  {@const active = item.key === selected && !adding}
  <button
    type="button"
    role="option"
    id="compute-item-{item.key}"
    aria-selected={active}
    tabindex={active ? 0 : -1}
    class="group relative flex w-full items-start gap-2.5 rounded-lg px-2.5 py-1.5 text-left transition-colors {active ? 'bg-surface-3' : 'hover:bg-surface-2'}"
    onclick={() => tab.select(item.key)}
  >
    {#if active}<span class="absolute inset-y-2 left-0 w-0.5 rounded-full bg-accent"></span>{/if}
    <span class="mt-0.5 grid size-7 shrink-0 place-items-center rounded-md {active ? 'bg-accent/15 text-accent' : 'bg-surface-2 text-muted group-hover:text-text'}">
      <Icon size={15} />
    </span>
    <span class="min-w-0 flex-1">
      <span class="flex items-center gap-1.5">
        <span class="min-w-0 flex-1 truncate text-[13px] font-medium" title={item.title}>{item.title}</span>
        <RunCounts running={running.get(item.key)?.running ?? 0} waiting={running.get(item.key)?.waiting ?? 0} />
      </span>
      <span class="block truncate text-[11.5px] text-faint" title={item.subtitle}>{item.subtitle}</span>
      <span class="mt-1 flex items-center gap-1.5 text-[11.5px] {toneText[tone[item.tone]]}">
        <StatusDot tone={tone[item.tone]} pulse={item.tone === "busy"} />
        <span class="truncate" title={item.status}>{item.status}</span>
      </span>
    </span>
  </button>
{/snippet}

{#snippet heading(text: string)}
  <h3 class="px-2.5 pt-2.5 pb-1 text-[11px] font-semibold tracking-wide text-faint uppercase">{text}</h3>
{/snippet}

<div class="flex items-center gap-2 px-4 pt-4 pb-1">
  <h2 class="flex-1 text-[14px] font-semibold tracking-tight">Compute</h2>
  <button
    type="button"
    class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text"
    aria-label="Add compute"
    title="Add a Slurm cluster or an SSH server"
    onclick={() => tab.edit(null)}
  >
    <CirclePlus size={16} />
  </button>
</div>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="min-h-0 flex-1 overflow-y-auto px-2 pb-3" role="listbox" aria-label="Compute" {onkeydown}>
  {#if loading && !data}
    <div class="space-y-2 p-1 pt-3">
      {#each [0, 1, 2, 3] as placeholder (placeholder)}<Skeleton class="h-14 w-full" />{/each}
    </div>
  {:else}
    {#if data?.error}
      <div role="alert" class="mx-1 mt-2 rounded-lg border border-danger/30 bg-danger/8 p-2.5 text-[12px]">
        <p class="flex items-center gap-1.5 font-medium text-danger"><FileWarning size={13} /> A targets file could not be read</p>
        <p class="selectable mt-1 leading-relaxed break-words whitespace-pre-line text-muted">{data.error}</p>
      </div>
    {/if}
    {@render heading("Clusters and servers")}
    {#each remote as item (item.key)}{@render row(item)}{/each}
    {#if adding}
      <div class="relative flex items-center gap-2.5 rounded-lg bg-surface-3 px-2.5 py-2">
        <span class="absolute inset-y-2 left-0 w-0.5 rounded-full bg-accent"></span>
        <span class="grid size-7 place-items-center rounded-md bg-accent/15 text-accent"><CirclePlus size={15} /></span>
        <span class="text-[13px] font-medium">New compute</span>
      </div>
    {:else if remote.length === 0 && !data?.error}
      <button
        type="button"
        class="mx-1 mt-1 w-[calc(100%-8px)] rounded-lg border border-dashed border-line-strong p-3 text-left hover:border-accent/50 hover:bg-surface-2"
        onclick={() => tab.edit(null)}
      >
        <span class="block text-[12.5px] font-medium">No clusters or servers yet</span>
        <span class="mt-0.5 block text-[11.5px] leading-relaxed text-muted">Add a Slurm cluster or an SSH server, reached with your SSH key.</span>
      </button>
    {/if}
    {@render heading("This computer")}
    {#each here as item (item.key)}{@render row(item)}{/each}
    {@render heading("Hubs")}
    {#each hubs as item (item.key)}{@render row(item)}{/each}
  {/if}
</div>

<div class="border-t border-line p-3">
  <button
    type="button"
    class="flex h-8 w-full items-center justify-center gap-1.5 rounded-lg border border-line bg-surface-2 text-[12.5px] font-medium hover:border-line-strong hover:bg-surface-3"
    onclick={() => tab.edit(null)}
  >
    <CirclePlus size={14} /> Add compute
  </button>
  <p class="mt-1.5 text-center text-[11px] leading-snug text-faint">A Slurm cluster or an SSH server, reached with your SSH key.</p>
</div>
