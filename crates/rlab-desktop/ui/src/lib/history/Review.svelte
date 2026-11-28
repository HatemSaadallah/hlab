<script lang="ts">
  // The selected card's gates and its independent check: start it, watch it run, read the
  // verdict with every finding (docs/ui-inventory.md §16).
  import { LoaderCircle, MousePointerClick, ShieldCheck, TriangleAlert } from "@lucide/svelte";
  import { commands } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import { cardStatus } from "$lib/status";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { toneSoft } from "$lib/ui/tone";
  import LoadError from "./LoadError.svelte";
  import { gateStatus } from "./look";
  import Verdict from "./Verdict.svelte";

  const review = new Live(() => commands.cardReview());
  const view = $derived(review.data);

  let starting = $state(false);
  let error = $state<string>();

  async function startCheck() {
    if (!view?.cardId) return;
    starting = true;
    error = await act(() => commands.startReviewCheck(view.cardId!));
    starting = false;
    void review.refresh();
  }
</script>

{#if review.loading}
  <div class="space-y-3 p-5" aria-busy="true">
    <Skeleton class="h-6 w-56" />
    <Skeleton class="h-20 w-full" />
    <Skeleton class="h-48 w-full" />
  </div>
{:else if review.error && !view}
  <LoadError what="the review" error={review.error} onretry={() => review.refresh()} />
{:else if !view?.cardId}
  <EmptyState icon={MousePointerClick} title="Select a card to see its review" detail="Its gates and the independent checker's verdict show here." />
{:else}
  <div class="flex flex-col gap-4 px-5 pt-4 pb-8">
    <header class="flex flex-wrap items-center gap-3">
      <div class="min-w-0 flex-1">
        <h2 class="truncate text-[15px] font-semibold tracking-tight" title={view.cardTitle}>Review of {view.cardTitle}</h2>
        <p class="text-[12px] text-muted">Gates rlab checks, and the independent checker's latest verdict.</p>
      </div>
      {#if view.status}<Badge tone={cardStatus[view.status].tone}>{cardStatus[view.status].label}</Badge>{/if}
    </header>

    <section class="flex flex-wrap items-center gap-3 rounded-panel border border-line bg-surface px-4 py-3" aria-label="Independent check">
      {#if view.checking}
        <LoaderCircle size={16} class="animate-spin text-info" />
        <div class="flex-1">
          <p class="text-[13px] font-medium">The independent check is running</p>
          <p class="text-[12px] text-muted">A checker is reviewing the work. The verdict appears below when it is done.</p>
        </div>
      {:else if view.canStart}
        <ShieldCheck size={16} class="text-info" />
        <div class="flex-1">
          <p class="text-[13px] font-medium">Ready for the independent check</p>
          <p class="text-[12px] text-muted">The work step is finished. A checker that did not do the work reviews it.</p>
        </div>
        <Button variant="primary" busy={starting} onclick={startCheck}>Run the check</Button>
      {:else}
        <ShieldCheck size={16} class="text-faint" />
        <p class="flex-1 text-[12.5px] text-muted">The independent check starts when the card's work step is finished.</p>
      {/if}
    </section>

    {#if error}<p role="alert" class="rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{error}</p>{/if}
    {#if view.lastError}
      <div role="alert" class="flex items-start gap-2 rounded-panel border border-danger/30 bg-danger/8 px-4 py-3 text-[12.5px]">
        <TriangleAlert size={15} class="mt-0.5 shrink-0 text-danger" />
        <div class="min-w-0">
          <p class="font-medium text-danger">The last check could not finish</p>
          <p class="selectable mt-0.5 break-words whitespace-pre-wrap text-muted">{view.lastError}</p>
        </div>
      </div>
    {/if}

    {#if view.gates.length > 0}
      <section aria-label="Gates">
        <h3 class="mb-2 text-[12px] font-semibold tracking-wide text-muted uppercase">Gates</h3>
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-2">
          {#each view.gates as gate (gate.id)}
            {@const look = gateStatus[gate.status]}
            <li class="flex items-start gap-3 rounded-lg border border-line bg-surface px-3 py-2.5">
              <span class="grid size-7 shrink-0 place-items-center rounded-full {toneSoft[look.tone]}"><look.icon size={14} /></span>
              <div class="min-w-0">
                <p class="text-[13px] font-medium">
                  <span class="font-mono text-[12px] text-muted">{gate.id}</span> {gate.title}
                </p>
                <p class="text-[12px] text-muted">
                  {look.label}{#if gate.failedAt !== null}{" "}at check #{gate.failedAt}{/if}
                </p>
                <p class="mt-0.5 text-[11.5px] leading-snug text-faint">Passes when {gate.meaning}.</p>
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    {#if view.verdictError}
      <p role="alert" class="rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{view.verdictError}</p>
    {:else if view.verdict}
      <Verdict verdict={view.verdict} />
    {:else}
      <EmptyState icon={ShieldCheck} title="No independent check yet" detail="When the work step is done, a checker reviews it and its verdict shows here." />
    {/if}
  </div>
{/if}
