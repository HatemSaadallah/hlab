<script lang="ts">
  // A keyboard shortcut, one key cap per key.
  let { keys }: { keys: string[] } = $props();
</script>

<span class="inline-flex shrink-0 items-center gap-0.5" aria-label={keys.join("+")}>
  {#each keys as key, index (index)}
    <kbd class="grid h-5 min-w-5 place-items-center rounded border border-line bg-surface-2 px-1 font-sans text-[11px] font-medium text-muted">{key}</kbd>
  {/each}
</span>
