<script lang="ts">
  // Area: create. Reviewing a proposed change to the approved workflow, shown by the plan
  // review for a planner that revises: the diff of every substep, what it does to the
  // time left and the running work, a shared note to the planner, and Approve or Discard,
  // both asked first.
  import { CircleAlert, GitPullRequestArrow, LoaderCircle, Rocket, Trash2 } from "@lucide/svelte";
  import { untrack } from "svelte";
  import { commands, type PlanReview, type ProposedRevision } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import NoteComposer from "./NoteComposer.svelte";
  import PlanGraph from "./PlanGraph.svelte";
  import PlanningState from "./PlanningState.svelte";
  import { stepKey, toggle, type StepKey } from "./review";
  import { approveDetail, countsLine, notePlan } from "./revision";
  import RevisionImpact from "./RevisionImpact.svelte";
  import RevisionStepCard from "./RevisionStepCard.svelte";
  import { confirmFirst, toast } from "./state.svelte";

  let { plannerId, review }: { plannerId: string; review: PlanReview } = $props();

  let selected = $state<StepKey[]>([]);
  let note = $state("");
  let restarting = $state(false);
  const revision = $derived<ProposedRevision | null>(review.revision);
  const revising = $derived(review.planner.state === "working");

  // A revised change may drop substeps; keep only the selected ones that still exist.
  $effect(() => {
    const current = revision;
    if (!current) return;
    const known = new Set(notePlan(current).majorSteps.flatMap((major) => [stepKey("major", major.id), ...major.substeps.map((substep) => stepKey("substep", substep.id))]));
    untrack(() => {
      if (selected.some((key) => !known.has(key))) selected = selected.filter((key) => known.has(key));
    });
  });

  function ontoggle(key: StepKey) {
    selected = toggle(selected, key);
  }

  function approve() {
    if (!revision) return;
    const draft = revision.draft;
    confirmFirst({
      title: `Approve revision ${revision.toRevision} of the workflow?`,
      detail: revising ? `The planner is still revising this change. Approving now applies this version and stops the planner. ${approveDetail(revision)}` : approveDetail(revision),
      confirmLabel: "Approve revision",
      danger: false,
      run: async () => {
        const error = await act(() => commands.approveRevision(plannerId, draft));
        if (!error) {
          selected = [];
          toast(`The workflow is now at revision ${revision.toRevision}.`);
        }
        return error;
      },
    });
  }

  function discard() {
    const at = revision ? ` at revision ${revision.fromRevision}` : "";
    confirmFirst({
      title: "Discard this change?",
      detail: `The proposed change is thrown away and the planner stops. The workflow stays as it is${at}, and the substeps held for the review are released. The planner's conversation stays in the history.`,
      confirmLabel: "Discard change",
      danger: true,
      run: async () => {
        const error = await act(() => commands.discardPlan(plannerId));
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
</script>

{#if !revision}
  <PlanningState planner={review.planner} {restarting} ondiscard={discard} onrestart={restart} discardLabel="Discard this change" />
{:else}
  <header class="shrink-0 border-b border-line bg-surface px-5 py-3.5">
    <div class="flex items-start gap-4">
      <div class="min-w-0 flex-1">
        <Badge tone="agent"><GitPullRequestArrow size={11} />Proposed change · revision {revision.fromRevision} → {revision.toRevision}</Badge>
        <h2 class="mt-1.5 truncate text-[17px] font-semibold tracking-tight" title={revision.plan.title}>{revision.plan.title}</h2>
        <p class="mt-0.5 text-[12.5px] text-muted tabular-nums">{countsLine(revision.counts)}</p>
        {#if revising}
          <p class="mt-1 flex items-center gap-1.5 text-[12.5px] text-agent" role="status">
            <LoaderCircle size={13} class="animate-spin" />The planner is revising the change; the new version replaces this one when it is ready.
          </p>
        {/if}
      </div>
      <div class="flex shrink-0 items-center gap-2 pt-1">
        <Button variant="ghost" class="hover:text-danger" onclick={discard}><Trash2 size={14} />Discard change</Button>
        <Button variant="primary" disabled={revision.problem !== null} onclick={approve}><Rocket size={14} />Approve revision</Button>
      </div>
    </div>
  </header>

  <div class="min-h-0 flex-1 overflow-y-auto">
    <div class="flex flex-col gap-4 px-5 pt-4 {selected.length > 0 ? 'pb-[300px]' : 'pb-8'}">
      <p class="selectable max-w-3xl text-[13.5px] leading-relaxed">{revision.summary}</p>
      {#if revision.problem}
        <p role="alert" class="flex items-start gap-2 rounded-lg border border-danger/35 bg-danger/10 px-3.5 py-2.5 text-[12.5px] leading-relaxed">
          <CircleAlert size={14} class="mt-0.5 shrink-0 text-danger" />
          <span>This change no longer fits the workflow, so it cannot be approved: {revision.problem} Ask the planner in the chat to draft it again, or discard it.</span>
        </p>
      {/if}
      <RevisionImpact {revision} />
      <p class="text-[12.5px] text-faint">Select substeps to leave the planner a note. It revises the change, and you review it again here.</p>
      {#each revision.majorSteps as step, index (step.id)}
        <RevisionStepCard {step} {index} {selected} {ontoggle} />
      {/each}
      <PlanGraph graph={revision.plan.graph} {selected} {ontoggle} />
    </div>
  </div>

  {#if selected.length > 0}
    <div class="pointer-events-none absolute inset-x-0 bottom-0">
      <NoteComposer {plannerId} plan={notePlan(revision)} plannerRunning={review.plannerRunning} {selected} bind:note {ontoggle} onclear={() => (selected = [])} />
    </div>
  {/if}
{/if}
