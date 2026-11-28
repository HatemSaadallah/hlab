<script lang="ts">
  // Area: board. The card list is the first ported screen; rebuild it around the workflow
  // (major steps → substeps with their live status), see docs/ui-inventory.md §3.
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import CardList from "./CardList.svelte";

  const overview = new Live(() => commands.overview());
</script>

<CardList {overview} />
