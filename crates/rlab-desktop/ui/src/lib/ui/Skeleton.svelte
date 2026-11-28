<script lang="ts">
  let { class: extra = "h-4 w-full" }: { class?: string } = $props();
</script>

<div class="animate-pulse rounded-md bg-surface-3 {extra}"></div>
