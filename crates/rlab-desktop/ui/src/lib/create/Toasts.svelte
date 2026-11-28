<script lang="ts">
  // Short messages after an action (resumed agents, About), bottom right above the
  // status bar. They fade on their own; errors stay twice as long.
  import { CircleAlert, Info, X } from "@lucide/svelte";
  import { fly } from "svelte/transition";
  import { createUi, dismissToast } from "./state.svelte";
</script>

<div class="pointer-events-none fixed right-4 bottom-10 z-40 flex w-[min(380px,calc(100vw-32px))] flex-col gap-2" role="status" aria-live="polite">
  {#each createUi.toasts as shown (shown.id)}
    <div
      transition:fly={{ y: 8, duration: 160 }}
      class="pointer-events-auto flex items-start gap-2.5 rounded-lg border bg-surface-2 px-3 py-2.5 text-[13px] shadow-panel {shown.error ? 'border-danger/40' : 'border-line'}"
    >
      {#if shown.error}<CircleAlert size={15} class="mt-0.5 shrink-0 text-danger" />{:else}<Info size={15} class="mt-0.5 shrink-0 text-accent" />{/if}
      <p class="selectable min-w-0 flex-1 leading-snug">{shown.text}</p>
      <button type="button" class="-m-1 grid size-6 shrink-0 place-items-center rounded text-faint hover:bg-surface-3 hover:text-text" aria-label="Dismiss" onclick={() => dismissToast(shown.id)}>
        <X size={13} />
      </button>
    </div>
  {/each}
</div>
