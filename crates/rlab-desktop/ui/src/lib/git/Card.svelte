<script lang="ts">
  import type { Snippet } from "svelte";

  type Props = { title?: string; count?: number; actions?: Snippet; children: Snippet; class?: string; label?: string };
  let { title, count, actions, children, class: extra = "", label }: Props = $props();
</script>

<section class="rounded-panel border border-line bg-surface shadow-panel {extra}" aria-label={label ?? title}>
  {#if title || actions}
    <header class="flex min-h-10 items-center gap-2 px-4 pt-3">
      {#if title}
        <h3 class="text-[11.5px] font-semibold tracking-wide text-faint uppercase">{title}</h3>
        {#if count !== undefined}
          <span class="rounded-full bg-surface-3 px-1.5 text-[11px] font-medium text-muted tabular-nums">{count}</span>
        {/if}
      {/if}
      <div class="ml-auto flex items-center gap-1">{@render actions?.()}</div>
    </header>
  {/if}
  <div class="px-4 pt-2 pb-4">{@render children()}</div>
</section>
