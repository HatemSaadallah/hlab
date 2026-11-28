<script lang="ts">
  // A conversation's entries. Runs of tool lines sit close together so the agent's words
  // stand out between them.
  import type { ChatEntry } from "$lib/ipc/bindings";
  import ChatLine from "./ChatLine.svelte";

  let { entries, offset = 0 }: { entries: ChatEntry[]; offset?: number } = $props();

  function gap(index: number): string {
    if (index === 0) return "";
    const tight = entries[index]?.kind === "tool" && entries[index - 1]?.kind === "tool";
    return tight ? "mt-1" : "mt-3.5";
  }
</script>

<div role="log" aria-label="Conversation" aria-live="polite">
  {#each entries as entry, index (offset + index)}
    <div class={gap(index)}><ChatLine {entry} /></div>
  {/each}
</div>
