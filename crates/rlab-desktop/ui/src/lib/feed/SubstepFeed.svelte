<script lang="ts">
  // Area: feed. The selected substep's header, status card, controls, activity and composer,
  // embedded by the board's Playbook under the workflow graph.
  import Placeholder from "$lib/shell/Placeholder.svelte";

  let { cardId }: { cardId: string } = $props();
</script>

<Placeholder area={`Substep feed for ${cardId}`} />
