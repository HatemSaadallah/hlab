<script lang="ts">
  // One card of settings: a title, what it is for, its fields, and an optional footer.
  import type { Component, Snippet } from "svelte";

  type Props = {
    title: string;
    detail?: string;
    icon?: Component;
    aside?: Snippet;
    footer?: Snippet;
    children?: Snippet;
  };
  let { title, detail, icon: Icon, aside, footer, children }: Props = $props();
</script>

<section class="rounded-panel border border-line bg-surface shadow-panel">
  <header class="flex items-start gap-3 px-5 pt-4">
    {#if Icon}
      <div class="mt-0.5 grid size-7 shrink-0 place-items-center rounded-lg bg-surface-3 text-muted"><Icon size={15} /></div>
    {/if}
    <div class="min-w-0 flex-1">
      <h3 class="text-[13.5px] font-semibold">{title}</h3>
      {#if detail}<p class="mt-0.5 text-[12.5px] leading-relaxed text-muted">{detail}</p>{/if}
    </div>
    {@render aside?.()}
  </header>
  <div class="space-y-5 px-5 pt-4 pb-5">{@render children?.()}</div>
  {#if footer}
    <footer class="rounded-b-[inherit] border-t border-line bg-surface-2/60 px-5 py-3">{@render footer()}</footer>
  {/if}
</section>
