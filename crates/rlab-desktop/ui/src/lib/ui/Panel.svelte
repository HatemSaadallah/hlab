<script lang="ts">
  import type { Snippet } from "svelte";

  type Props = { title?: string; subtitle?: string; actions?: Snippet; children?: Snippet; class?: string };
  let { title, subtitle, actions, children, class: extra = "" }: Props = $props();
</script>

<section class="rounded-panel border border-line bg-surface shadow-panel {extra}">
  {#if title || actions}
    <header class="flex items-center gap-3 border-b border-line px-4 py-3">
      <div class="min-w-0 flex-1">
        {#if title}<h3 class="truncate text-[13px] font-semibold">{title}</h3>{/if}
        {#if subtitle}<p class="truncate text-[12px] text-muted">{subtitle}</p>{/if}
      </div>
      {@render actions?.()}
    </header>
  {/if}
  <div class="p-4">{@render children?.()}</div>
</section>
