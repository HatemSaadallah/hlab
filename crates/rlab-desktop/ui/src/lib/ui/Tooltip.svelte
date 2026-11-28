<script lang="ts">
  import { Tooltip } from "bits-ui";
  import type { Snippet } from "svelte";

  let { text, children }: { text: string; children: Snippet } = $props();
</script>

<Tooltip.Provider delayDuration={350}>
  <Tooltip.Root>
    <Tooltip.Trigger>
      {#snippet child({ props })}<span {...props} class="inline-flex">{@render children()}</span>{/snippet}
    </Tooltip.Trigger>
    <Tooltip.Portal>
      <Tooltip.Content sideOffset={6} class="z-50 max-w-xs rounded-md border border-line bg-surface-3 px-2 py-1 text-[12px] text-text shadow-panel">
        {text}
      </Tooltip.Content>
    </Tooltip.Portal>
  </Tooltip.Root>
</Tooltip.Provider>
