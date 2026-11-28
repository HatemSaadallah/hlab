<script lang="ts">
  // Compute targets tab: the project's targets file and the researcher's own. The
  // Compute tab reads them again after a save.
  import type { SettingsView } from "$lib/ipc/bindings";
  import type { SettingsSession } from "../session.svelte";
  import NoProject from "./NoProject.svelte";
  import TargetsEditor from "./TargetsEditor.svelte";

  let { session, view }: { session: SettingsSession; view: SettingsView } = $props();
</script>

<div class="space-y-4">
  {#if view.targets.project}
    <TargetsEditor
      {session}
      id="projectTargets"
      file={view.targets.project}
      title="Project targets"
      detail="Clusters and servers everyone on this project can run on. A target here wins over a personal one with the same name."
    />
  {:else}
    <NoProject what="edit its compute targets" />
  {/if}
  {#if view.targets.personal}
    <TargetsEditor
      {session}
      id="personalTargets"
      file={view.targets.personal}
      title="Your targets"
      detail="Your own clusters and servers, available in every project."
    />
  {:else}
    <p class="rounded-panel border border-line bg-surface-2 px-4 py-3 text-[12.5px] text-muted">
      Personal targets need HOME or XDG_CONFIG_HOME to be set.
    </p>
  {/if}
</div>
