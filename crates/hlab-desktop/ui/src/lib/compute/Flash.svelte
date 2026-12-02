<script lang="ts">
  // The outcome of the last action: green for done, red for what went wrong.
  import { CircleCheck, TriangleAlert, X } from "@lucide/svelte";
  import { fly } from "svelte/transition";
  import type { FlashMessage } from "./tab";

  let { message, ondismiss }: { message: FlashMessage | null; ondismiss: () => void } = $props();
</script>

{#if message}
  <div
    role={message.error ? "alert" : "status"}
    transition:fly={{ y: -6, duration: 160 }}
    class="flex items-start gap-2.5 rounded-lg border px-3 py-2 text-[12.5px] {message.error
      ? 'border-danger/30 bg-danger/10 text-danger'
      : 'border-success/30 bg-success/10 text-success'}"
  >
    <span class="mt-px shrink-0">
      {#if message.error}<TriangleAlert size={14} />{:else}<CircleCheck size={14} />{/if}
    </span>
    <span class="selectable min-w-0 flex-1 leading-relaxed">{message.text}</span>
    <button type="button" class="grid size-5 shrink-0 place-items-center rounded hover:bg-surface-3" aria-label="Dismiss message" onclick={ondismiss}>
      <X size={13} />
    </button>
  </div>
{/if}
