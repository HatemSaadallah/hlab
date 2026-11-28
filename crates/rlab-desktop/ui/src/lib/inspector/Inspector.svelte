<script lang="ts">
  // The centre column's tabs. Each tab's content belongs to its area.
  import Playbook from "$lib/board/Playbook.svelte";
  import ComputeTab from "$lib/compute/ComputeTab.svelte";
  import GitTab from "$lib/git/GitTab.svelte";
  import DecisionLog from "$lib/history/DecisionLog.svelte";
  import Review from "$lib/history/Review.svelte";
  import Runs from "$lib/history/Runs.svelte";
  import Timeline from "$lib/history/Timeline.svelte";
  import { ui, type InspectorTab } from "$lib/shell/ui.svelte";

  const tabs: { id: InspectorTab; label: string }[] = [
    { id: "playbook", label: "Playbook" },
    { id: "timeline", label: "Timeline" },
    { id: "runs", label: "Runs" },
    { id: "review", label: "Review" },
    { id: "git", label: "Git" },
    { id: "compute", label: "Compute" },
    { id: "decisions", label: "Decision log" },
  ];
</script>

<div class="flex h-full min-h-0 min-w-0 flex-col">
  <div role="tablist" aria-label="Inspector" class="flex min-w-0 shrink-0 items-center gap-1 overflow-x-auto border-b border-line px-3">
    {#each tabs as tab (tab.id)}
      <button
        type="button"
        role="tab"
        aria-selected={ui.tab === tab.id}
        class="relative shrink-0 px-2.5 py-2.5 text-[13px] font-medium transition-colors {ui.tab === tab.id ? 'text-text' : 'text-muted hover:text-text'}"
        onclick={() => (ui.tab = tab.id)}
      >
        {tab.label}
        {#if ui.tab === tab.id}<span class="absolute inset-x-2 -bottom-px h-0.5 rounded-full bg-accent"></span>{/if}
      </button>
    {/each}
  </div>
  <div role="tabpanel" class="min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto">
    {#if ui.tab === "playbook"}<Playbook />
    {:else if ui.tab === "timeline"}<Timeline />
    {:else if ui.tab === "runs"}<Runs />
    {:else if ui.tab === "review"}<Review />
    {:else if ui.tab === "git"}<GitTab />
    {:else if ui.tab === "compute"}<ComputeTab />
    {:else}<DecisionLog />{/if}
  </div>
</div>
