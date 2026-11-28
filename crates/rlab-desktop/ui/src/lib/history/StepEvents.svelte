<script lang="ts">
  // Area: history. The compact, readable list of one step's events, shown under a step row
  // in the board's Playbook ("Open in Timeline" leads to the full view).
  import Placeholder from "$lib/shell/Placeholder.svelte";

  let { cardId, stepId }: { cardId: string; stepId: string } = $props();
</script>

<Placeholder area={`Events of ${cardId} / ${stepId}`} compact />
