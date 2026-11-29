<script lang="ts">
  // The centre column's tabs. Each tab's content belongs to its area.
  import Playbook from "$lib/board/Playbook.svelte";
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import RunCounts from "$lib/compute/RunCounts.svelte";
  import { runSummary } from "$lib/compute/format";
  import { ui, type InspectorTab } from "$lib/shell/ui.svelte";
  import Lazy from "$lib/ui/Lazy.svelte";

  // Tabs other than the playbook load the first time they open.
  const loaders = {
    timeline: () => import("$lib/history/Timeline.svelte"),
    runs: () => import("$lib/history/Runs.svelte"),
    review: () => import("$lib/history/Review.svelte"),
    findings: () => import("$lib/findings/FindingsTab.svelte"),
    git: () => import("$lib/git/GitTab.svelte"),
    compute: () => import("$lib/compute/ComputeTab.svelte"),
    decisions: () => import("$lib/history/DecisionLog.svelte"),
  };

  // How many runs Assay started are running or waiting anywhere, over the Compute tab's name.
  const running = new Live(() => commands.computeRunning());
  const computeSummary = $derived(running.data ? runSummary(running.data.running, running.data.waiting) : undefined);

  const tabs: { id: InspectorTab; label: string }[] = [
    { id: "playbook", label: "Playbook" },
    { id: "timeline", label: "Timeline" },
    { id: "runs", label: "Runs" },
    { id: "review", label: "Review" },
    { id: "findings", label: "Findings" },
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
        title={tab.id === "compute" ? computeSummary : undefined}
        class="relative shrink-0 px-2.5 py-2.5 text-[13px] font-medium transition-colors {ui.tab === tab.id ? 'text-text' : 'text-muted hover:text-text'}"
        onclick={() => (ui.tab = tab.id)}
      >
        {tab.label}
        {#if tab.id === "compute" && running.data}
          <span class="absolute -top-0.5 -right-1.5" aria-hidden="true"><RunCounts running={running.data.running} waiting={running.data.waiting} size="sm" /></span>
        {/if}
        {#if ui.tab === tab.id}<span class="absolute inset-x-2 -bottom-px h-0.5 rounded-full bg-accent"></span>{/if}
      </button>
    {/each}
  </div>
  <div role="tabpanel" class="min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto">
    {#if ui.tab === "playbook"}<Playbook />
    {:else}
      {#key ui.tab}<Lazy load={loaders[ui.tab]} />{/key}
    {/if}
  </div>
</div>
