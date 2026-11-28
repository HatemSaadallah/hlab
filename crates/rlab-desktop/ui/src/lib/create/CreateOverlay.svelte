<script lang="ts">
  // Area: create. Fills the window body while a new project or a new plan is being set
  // up (ui.create), in place of the board, inspector and chat.
  import { fade } from "svelte/transition";
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import NewProject from "./NewProject.svelte";
  import PromptComposer from "./PromptComposer.svelte";

  const status = new Live(() => commands.createStatus());
</script>

<div class="relative min-h-0 flex-1 overflow-y-auto bg-bg" in:fade={{ duration: 140 }}>
  <div class="pointer-events-none absolute inset-x-0 top-0 h-72 bg-gradient-to-b from-accent/6 to-transparent"></div>
  {#if ui.create === "project"}
    <NewProject status={status.data} />
  {:else}
    <PromptComposer {status} />
  {/if}
</div>
