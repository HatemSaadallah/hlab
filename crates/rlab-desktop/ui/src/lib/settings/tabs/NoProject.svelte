<script lang="ts">
  import { FolderOpen } from "@lucide/svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";

  let { what }: { what: string } = $props();
</script>

<div class="rounded-panel border border-dashed border-line">
  <EmptyState icon={FolderOpen} title="No research project is open" detail="Open a project from the top bar to {what}." />
</div>
