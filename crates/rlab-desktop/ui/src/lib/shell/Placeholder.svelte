<script lang="ts">
  // Marks an area not yet ported from the GPUI studio.
  let { area, compact = false }: { area: string; compact?: boolean } = $props();
</script>

<div class="flex h-full items-center justify-center text-[12px] text-faint {compact ? '' : 'p-6'}">
  {area}
</div>
