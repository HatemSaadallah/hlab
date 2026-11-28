<script lang="ts">
  // A screen that could not load: what went wrong, in the researcher's words, and a retry.
  import { RefreshCw, TriangleAlert } from "@lucide/svelte";
  import Button from "$lib/ui/Button.svelte";

  let { what, error, onretry }: { what: string; error: string; onretry: () => void } = $props();
</script>

<div role="alert" class="m-5 flex items-start gap-3 rounded-panel border border-danger/30 bg-danger/8 p-4">
  <TriangleAlert size={16} class="mt-0.5 shrink-0 text-danger" />
  <div class="min-w-0 flex-1">
    <p class="text-[13px] font-medium text-danger">Could not load {what}</p>
    <p class="selectable mt-1 text-[12.5px] break-words text-muted">{error}</p>
  </div>
  <Button size="sm" onclick={onretry}><RefreshCw size={13} />Try again</Button>
</div>
