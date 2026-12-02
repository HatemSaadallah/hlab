<script lang="ts">
  // A labelled control with its hint, or what is wrong with it.
  import { CircleAlert } from "@lucide/svelte";
  import type { Snippet } from "svelte";

  type Props = { label: string; hint?: string; error?: string | null; for?: string; aside?: Snippet; children: Snippet };
  let { label, hint, error, for: target, aside, children }: Props = $props();
</script>

<div class="space-y-1.5">
  <div class="flex items-baseline gap-2">
    <label for={target} class="text-[12.5px] font-medium text-text">{label}</label>
    {@render aside?.()}
  </div>
  {@render children()}
  {#if error}
    <p class="flex items-center gap-1.5 text-[12px] text-danger" role="alert"><CircleAlert size={13} />{error}</p>
  {:else if hint}
    <p class="text-[12px] leading-relaxed text-muted">{hint}</p>
  {/if}
</div>
