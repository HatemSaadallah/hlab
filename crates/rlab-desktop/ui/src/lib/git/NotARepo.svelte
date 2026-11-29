<script lang="ts">
  import { FolderGit2 } from "@lucide/svelte";
  import { commands } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import { gitUi, run } from "./actions.svelte";

  let { onchanged }: { onchanged: () => void } = $props();

  async function start() {
    await run("init", () => commands.gitInit());
    onchanged();
  }
</script>

<div class="rounded-panel border border-dashed border-line-strong bg-surface">
  <EmptyState
    icon={FolderGit2}
    title="This project is not in a git repository yet"
    detail="Git keeps every version of your work, so you can see what changed and go back. Once it is on, Assay commits each substep as it passes its check."
  >
    <Button variant="primary" class="mt-2" busy={gitUi.pending === "init"} onclick={start}>Start tracking it with git</Button>
  </EmptyState>
</div>
