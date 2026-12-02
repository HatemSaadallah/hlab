<script lang="ts">
  // The outcome of the last git action: a plain sentence, and git's own words on request.
  import { CircleCheck, TriangleAlert, X } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import { dismiss, gitUi } from "./actions.svelte";

  let showDetail = $state(false);
  $effect(() => {
    // A new message starts with its detail folded.
    void gitUi.message;
    showDetail = false;
  });
</script>

<div aria-live="polite">
  {#if gitUi.message}
    {@const message = gitUi.message}
    <div
      transition:slide={{ duration: 160 }}
      role={message.ok ? "status" : "alert"}
      class="flex items-start gap-2.5 rounded-panel border px-3.5 py-2.5 text-[13px] {message.ok
        ? 'border-success/25 bg-success/8 text-text'
        : 'border-danger/30 bg-danger/8 text-text'}"
    >
      <span class="mt-px {message.ok ? 'text-success' : 'text-danger'}">
        {#if message.ok}<CircleCheck size={15} />{:else}<TriangleAlert size={15} />{/if}
      </span>
      <div class="min-w-0 flex-1">
        <p class="selectable">{message.text}</p>
        {#if message.detail}
          <button type="button" class="mt-0.5 text-[12px] text-muted underline-offset-2 hover:text-text hover:underline" onclick={() => (showDetail = !showDetail)}>
            {showDetail ? "Hide what git said" : "Show what git said"}
          </button>
          {#if showDetail}
            <pre class="mt-1.5 max-h-40 overflow-auto rounded-md bg-surface-2 p-2 font-mono text-[11.5px] whitespace-pre-wrap text-muted">{message.detail}</pre>
          {/if}
        {/if}
      </div>
      <button type="button" class="grid size-6 shrink-0 place-items-center rounded text-muted hover:bg-surface-3 hover:text-text" aria-label="Dismiss" onclick={dismiss}>
        <X size={14} />
      </button>
    </div>
  {/if}
</div>
