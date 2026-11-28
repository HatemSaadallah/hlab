<script lang="ts">
  // Area: create. Reviewing a planner's proposed workflow, embedded by the board's Playbook
  // when a planner card is selected.
  import Placeholder from "$lib/shell/Placeholder.svelte";

  let { plannerId }: { plannerId: string } = $props();
</script>

<Placeholder area={`Plan review for ${plannerId}`} />
