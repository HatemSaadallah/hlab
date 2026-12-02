<script lang="ts">
  // Area: feed. The selected substep's header, status card, controls, activity and composer,
  // embedded by the board's Playbook under the workflow graph.
  import FeedBody from "./FeedBody.svelte";

  let { cardId }: { cardId: string } = $props();
</script>

<!-- A fresh feed per card: its draft, reopen box and "show earlier" belong to that card. -->
{#key cardId}
  <FeedBody {cardId} />
{/key}
