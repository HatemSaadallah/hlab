<script lang="ts">
  // Area: create. Reviewing a planner's proposed workflow, embedded by the board's Playbook
  // when a planner card is selected: approve it, discard it, or select steps and send the
  // planner one shared note.
  import { CircleAlert, LoaderCircle, Rocket, Sparkles, Trash2 } from "@lucide/svelte";
  import { untrack } from "svelte";
  import { commands } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import MajorStepCard from "./MajorStepCard.svelte";
  import NoteComposer from "./NoteComposer.svelte";
  import PlanGraph from "./PlanGraph.svelte";
  import PlanningState from "./PlanningState.svelte";
  import RevisionReview from "./RevisionReview.svelte";
  import { counted, stepKey, toggle, type StepKey } from "./review";
  import { confirmFirst, toast } from "./state.svelte";

  let { plannerId }: { plannerId: string } = $props();

  const review = new Live(() => commands.planReview(plannerId));
  let selected = $state<StepKey[]>([]);
  // Kept here so closing the note (Escape, or removing the last step) never loses it.
  let note = $state("");
  let restarting = $state(false);
  const plan = $derived(review.data?.plan ?? undefined);
  const revising = $derived(review.data?.planner.state === "working");

  $effect(() => {
    void plannerId;
    untrack(() => {
      selected = [];
      note = "";
      void review.refresh();
    });
  });

  // A revised plan may drop steps; keep only the selected ones that still exist.
  $effect(() => {
    const current = plan;
    if (!current) return;
    const known = new Set(current.majorSteps.flatMap((major) => [stepKey("major", major.id), ...major.substeps.map((substep) => stepKey("substep", substep.id))]));
    untrack(() => {
      if (selected.some((key) => !known.has(key))) selected = selected.filter((key) => known.has(key));
    });
  });

  function ontoggle(key: StepKey) {
    selected = toggle(selected, key);
  }

  function approve() {
    if (!plan) return;
    const revision = plan.revision;
    const ready = plan.readyCount === 1 ? "1 substep starts" : `${plan.readyCount} substeps start`;
    confirmFirst({
      title: "Approve and start this workflow?",
      detail: revising
        ? `The planner is still revising this plan. Approving now starts this version and stops the planner, so its revision is lost. ${ready} right away.`
        : `${ready} right away; the rest follow as their prerequisites pass. Every substep is checked independently before work that depends on it begins.`,
      confirmLabel: revising ? "Approve this version" : "Approve & start",
      danger: false,
      run: async () => {
        const error = await act(() => commands.approvePlan(plannerId, revision));
        if (!error) selected = [];
        return error;
      },
    });
  }

  async function restart() {
    restarting = true;
    const error = await act(() => commands.restartPlanner(plannerId));
    restarting = false;
    if (error) toast(error, true);
  }

  function discard() {
    confirmFirst({
      title: "Discard this plan?",
      detail: "The proposed workflow is thrown away and the planner stops. Its conversation stays in the history, and you can plan again from a new prompt.",
      confirmLabel: "Discard plan",
      danger: true,
      run: async () => {
        const error = await act(() => commands.discardPlan(plannerId));
        if (!error) selected = [];
        return error;
      },
    });
  }
</script>

<div class="relative flex h-full min-h-0 flex-col" aria-label="Plan review">
  {#if review.loading}
    <div class="space-y-3 p-5"><Skeleton class="h-6 w-1/2" /><Skeleton class="h-4 w-1/3" /><Skeleton class="h-48 w-full" /><Skeleton class="h-32 w-full" /></div>
  {:else if review.error}
    <EmptyState icon={CircleAlert} title="The plan could not be read" detail={review.error}>
      <Button size="sm" onclick={() => review.refresh()}>Try again</Button>
    </EmptyState>
  {:else if review.data?.isRevision}
    {#key plannerId}<RevisionReview {plannerId} review={review.data} />{/key}
  {:else if !plan}
    {#if review.data}<PlanningState planner={review.data.planner} {restarting} ondiscard={discard} onrestart={restart} />{/if}
  {:else}
    <header class="shrink-0 border-b border-line bg-surface px-5 py-3.5">
      <div class="flex items-start gap-4">
        <div class="min-w-0 flex-1">
          <Badge tone="agent"><Sparkles size={11} />Proposed workflow</Badge>
          <h2 class="mt-1.5 truncate text-[17px] font-semibold tracking-tight" title={plan.title}>{plan.title}</h2>
          <p class="mt-0.5 text-[12.5px] text-muted tabular-nums">
            {counted(plan.majorSteps.length, "major step")} · {counted(plan.substepCount, "substep")} · {plan.readyCount} start right away
          </p>
          {#if revising}
            <p class="mt-1 flex items-center gap-1.5 text-[12.5px] text-agent" role="status">
              <LoaderCircle size={13} class="animate-spin" />The planner is revising the plan; the new version replaces this one when it is ready.
            </p>
          {/if}
        </div>
        <div class="flex shrink-0 items-center gap-2 pt-1">
          <Button variant="ghost" class="hover:text-danger" onclick={discard}><Trash2 size={14} />Discard plan</Button>
          <Button variant="primary" onclick={approve}><Rocket size={14} />Approve workflow & start</Button>
        </div>
      </div>
    </header>

    <div class="min-h-0 flex-1 overflow-y-auto">
      <div class="flex flex-col gap-4 px-5 pt-4 {selected.length > 0 ? 'pb-[300px]' : 'pb-8'}">
        {#if plan.summary}<p class="selectable max-w-3xl text-[13.5px] leading-relaxed text-muted">{plan.summary}</p>{/if}
        <p class="text-[12.5px] text-faint">Select steps to leave the planner a note. It revises the plan, and you review it again here.</p>
        <PlanGraph graph={plan.graph} {selected} {ontoggle} />
        {#each plan.majorSteps as major, index (major.id)}
          <MajorStepCard {major} {index} {selected} {ontoggle} />
        {/each}
      </div>
    </div>

    {#if selected.length > 0}
      <div class="pointer-events-none absolute inset-x-0 bottom-0">
        <NoteComposer {plannerId} {plan} plannerRunning={review.data?.plannerRunning ?? false} {selected} bind:note {ontoggle} onclear={() => (selected = [])} />
      </div>
    {/if}
  {/if}
</div>
