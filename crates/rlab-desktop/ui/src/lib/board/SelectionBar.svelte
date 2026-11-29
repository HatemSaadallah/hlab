<script lang="ts">
  // Under the board while several substeps are selected: how many, the common actions,
  // and a way out. The right-click menu has the rest.
  import { ChevronDown, X } from "@lucide/svelte";
  import { commands, type SelectionAction } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import { clearSelection, selection } from "./selection.svelte";

  let { onresult }: { onresult: (text: string, error: boolean) => void } = $props();
  let busy = $state(false);

  async function act(action: SelectionAction) {
    busy = true;
    const result = await commands.selectionAct([...selection.ids], action);
    busy = false;
    onresult(result.status === "ok" ? result.data : result.error, result.status === "error");
  }

  function more(event: MouseEvent) {
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    selection.menu = { x: rect.left, y: rect.top - 4 };
  }
</script>

{#if selection.ids.length > 1}
  <div class="mx-2 mb-2 flex items-center gap-1.5 rounded-lg border border-line-strong bg-surface-3 py-1.5 pr-1.5 pl-3 shadow-panel" role="toolbar" aria-label="Selected substeps">
    <span class="flex-1 text-[12.5px] font-semibold whitespace-nowrap tabular-nums">{selection.ids.length} selected</span>
    <Button size="sm" variant="primary" disabled={busy} onclick={() => act({ kind: "start" })}>Start</Button>
    <Button size="sm" disabled={busy} onclick={() => act({ kind: "stop" })}>Stop</Button>
    <Button size="sm" onclick={more}>More <ChevronDown size={12} /></Button>
    <button type="button" class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text" aria-label="Clear the selection" title="Clear (Esc)" onclick={clearSelection}><X size={14} /></button>
  </div>
{/if}
