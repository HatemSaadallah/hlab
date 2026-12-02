<script lang="ts">
  // The popover's last line: what went wrong, "Saved", or what to expect from a change.
  import { CircleAlert, CircleCheck } from "@lucide/svelte";
  import type { Edit } from "./edit.svelte";

  let { edit, note }: { edit: Edit; note?: string } = $props();
</script>

<footer class="sticky bottom-0 z-10 flex min-h-10 shrink-0 items-start gap-2 border-t border-line bg-surface-2 px-4 py-2.5 text-[12px]" aria-live="polite">
  {#if edit.error}
    <CircleAlert size={14} class="mt-px shrink-0 text-danger" />
    <span role="alert" class="selectable min-w-0 flex-1 text-danger">{edit.error}</span>
  {:else if edit.busy}
    <span class="mt-0.5 size-3 shrink-0 animate-spin rounded-full border-2 border-muted border-r-transparent"></span>
    <span class="text-muted">Saving…</span>
  {:else if edit.saved}
    <CircleCheck size={14} class="mt-px shrink-0 text-success" />
    <span class="text-muted">Saved.{note ? ` ${note}` : ""}</span>
  {:else if note}
    <span class="text-faint">{note}</span>
  {/if}
</footer>
