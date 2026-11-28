<script lang="ts">
  import type { Component, Snippet } from "svelte";

  type Props = { icon?: Component; title: string; detail?: string; children?: Snippet };
  let { icon: Icon, title, detail, children }: Props = $props();
</script>

<div class="flex flex-col items-center justify-center gap-2 px-6 py-12 text-center">
  {#if Icon}
    <div class="mb-1 grid size-10 place-items-center rounded-xl bg-surface-2 text-faint"><Icon size={20} /></div>
  {/if}
  <p class="text-[13.5px] font-medium">{title}</p>
  {#if detail}<p class="max-w-sm text-[12.5px] text-muted">{detail}</p>{/if}
  {@render children?.()}
</div>
