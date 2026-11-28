<script lang="ts">
  import { TriangleAlert, X } from "@lucide/svelte";
  import { commands } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";

  let { error }: { error: string | null | undefined } = $props();
</script>

{#if error}
  <div role="alert" class="flex items-center gap-2 border-b border-danger/30 bg-danger/10 px-4 py-2 text-[12.5px] text-danger">
    <TriangleAlert size={14} />
    <span class="selectable min-w-0 flex-1">{error}</span>
    <button type="button" class="grid size-6 place-items-center rounded hover:bg-danger/15" aria-label="Dismiss" onclick={() => act(() => commands.dismissError())}>
      <X size={14} />
    </button>
  </div>
{/if}
