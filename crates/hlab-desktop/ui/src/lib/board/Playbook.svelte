<script lang="ts">
  // The Playbook tab. A workflow task shows the workflow graph, its substep and the
  // substep's feed; a planner shows its plan review; every task shows its playbook steps.
  import { FolderOpen, MousePointerClick, PanelLeftOpen, Trash2 } from "@lucide/svelte";
  import PlanReview from "$lib/create/PlanReview.svelte";
  import SubstepFeed from "$lib/feed/SubstepFeed.svelte";
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import GraphPanel from "./GraphPanel.svelte";
  import PlaybookSteps from "./PlaybookSteps.svelte";
  import SubstepHeading from "./SubstepHeading.svelte";

  const playbook = new Live(() => commands.playbook());
  const view = $derived(playbook.data);
</script>

{#snippet showBoard()}
  {#if !ui.boardOpen}
    <Button variant="secondary" size="sm" onclick={() => (ui.boardOpen = true)}><PanelLeftOpen size={14} />Show the workflow</Button>
  {/if}
{/snippet}

{#if playbook.loading}
  <div class="mx-auto max-w-[1080px] space-y-4 px-6 py-6" aria-busy="true" aria-label="Loading the playbook">
    <Skeleton class="h-6 w-1/3" />
    <Skeleton class="h-56 w-full rounded-panel" />
    <Skeleton class="h-4 w-1/2" />
    <Skeleton class="h-24 w-full rounded-panel" />
  </div>
{:else if playbook.error && !view}
  <div class="mx-auto max-w-xl px-6 py-10">
    <div class="rounded-panel border border-danger/30 bg-danger/10 p-4 text-[13px] text-danger" role="alert">
      <p class="font-medium">The playbook could not be read.</p>
      <p class="selectable mt-1 text-[12.5px] text-danger/90">{playbook.error}</p>
      <Button size="sm" class="mt-3" onclick={() => playbook.refresh()}>Try again</Button>
    </div>
  </div>
{:else if !view?.hasProject}
  <EmptyState icon={FolderOpen} title="No research project open" detail="Open a project folder, or create a new one from the top bar, to see its workflow here." />
{:else if view.kind === "nothing" || !view.cardId}
  <EmptyState icon={MousePointerClick} title="Pick a step to see its playbook" detail="Choose a substep or task from the workflow on the left.">
    <div class="mt-2">{@render showBoard()}</div>
  </EmptyState>
{:else if view.kind === "planner"}
  <PlanReview plannerId={view.cardId} />
{:else if view.kind === "discarded-plan"}
  <EmptyState icon={Trash2} title="This plan was discarded" detail="Nothing from it runs. Its conversation stays in the history. Plan again from a new prompt when you are ready.">
    <Button variant="primary" size="sm" class="mt-2" onclick={() => (ui.create = "prompt")}>Plan from a prompt</Button>
  </EmptyState>
{:else}
  <article class="mx-auto max-w-[1080px] space-y-6 px-6 pt-5 pb-10">
    <div class="flex items-start gap-3">
      <div class="min-w-0 flex-1">
        <p class="text-[11.5px] font-semibold tracking-wider text-faint uppercase">{view.workflow ? "Workflow" : "Task"}</p>
        <h1 class="selectable mt-0.5 text-[20px] leading-tight font-semibold tracking-tight text-balance">
          {view.workflow?.title ?? view.cardTitle}
        </h1>
      </div>
      {@render showBoard()}
    </div>

    {#if playbook.error}
      <p class="selectable rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger" role="alert">{playbook.error}</p>
    {/if}

    {#if view.workflow}
      <GraphPanel graph={view.workflow.graph} onchanged={() => playbook.refresh()} />
      {#if view.workflow.substep}
        <div class="space-y-4 border-t border-line pt-5">
          <SubstepHeading substep={view.workflow.substep} />
          <SubstepFeed cardId={view.cardId} />
        </div>
      {/if}
    {/if}

    <PlaybookSteps cardId={view.cardId} steps={view.steps} openStep={view.openStep} />
  </article>
{/if}
