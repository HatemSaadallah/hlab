<script lang="ts">
  import { Minus, Plus, Undo2 } from "@lucide/svelte";
  import type { ChangeRow } from "$lib/ipc/bindings";
  import { toneSoft } from "$lib/ui/tone";
  import { changeKind } from "./format";

  type Props = {
    change: ChangeRow;
    selected: boolean;
    working: boolean;
    onselect: () => void;
    onstage: () => void;
    ondiscard: () => void;
  };
  let { change, selected, working, onselect, onstage, ondiscard }: Props = $props();
  const kind = $derived(changeKind[change.kind]);
  const iconButton = "grid size-6.5 place-items-center rounded-md text-muted hover:bg-surface-3 hover:text-text disabled:opacity-40";
</script>

<div class="group relative flex items-center rounded-lg transition-colors {selected ? 'bg-surface-3' : 'hover:bg-surface-2'}">
  {#if selected}<span class="absolute inset-y-1.5 left-0 w-0.5 rounded-full bg-accent"></span>{/if}
  <button
    type="button"
    data-path={change.path}
    aria-expanded={selected}
    class="flex min-w-0 flex-1 items-center gap-2.5 py-1.5 pr-2 pl-2.5 text-left"
    title={change.original ? `${change.path}, renamed from ${change.original}` : change.path}
    onclick={onselect}
  >
    <span class="grid size-5 shrink-0 place-items-center rounded font-mono text-[11px] font-semibold {toneSoft[kind.tone]}" title={kind.label}>{kind.letter}</span>
    <span class="min-w-0 truncate text-[13px] {change.kind === 'deleted' ? 'text-muted line-through' : 'text-text'}">{change.file}</span>
    {#if change.folder}<span class="min-w-0 flex-1 truncate text-[12px] text-faint">{change.folder}</span>{:else}<span class="flex-1"></span>{/if}
    {#if change.partlyStaged}
      <span class="shrink-0 rounded-full bg-info/12 px-1.5 text-[11px] font-medium text-info" title="Some changes are staged; the file changed again since">partly staged</span>
    {:else if change.staged}
      <span class="shrink-0 rounded-full bg-accent/12 px-1.5 text-[11px] font-medium text-accent">staged</span>
    {/if}
  </button>
  <div class="flex shrink-0 items-center gap-0.5 pr-1.5 {selected ? '' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100'}">
    <button type="button" class={iconButton} disabled={working} aria-label="Discard changes to {change.path}" title="Discard changes" onclick={ondiscard}>
      <Undo2 size={14} />
    </button>
    <button
      type="button"
      class={iconButton}
      disabled={working}
      aria-label="{change.staged ? 'Unstage' : 'Stage'} {change.path}"
      title={change.staged ? "Unstage" : "Stage"}
      onclick={onstage}
    >
      {#if change.staged}<Minus size={14} />{:else}<Plus size={14} />{/if}
    </button>
  </div>
</div>
