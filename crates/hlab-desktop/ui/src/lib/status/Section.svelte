<script lang="ts">
  import type { Snippet } from "svelte";

  /** A titled group of controls inside a footer popover. */
  let { title, hint, children }: { title: string; hint?: string; children: Snippet } = $props();
</script>

<section class="space-y-2">
  <header class="flex items-baseline gap-2">
    <h4 class="text-[12px] font-semibold tracking-wide text-muted uppercase">{title}</h4>
    {#if hint}<span class="truncate text-[12px] text-faint" title={hint}>{hint}</span>{/if}
  </header>
  {@render children()}
</section>
