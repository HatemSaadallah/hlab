<script lang="ts">
  // One experiment under a hypothesis: its plan review, what it tried, its check and the
  // second analyst, then the evidence table and its actions.
  import { ArrowUpRight } from "@lucide/svelte";
  import { commands, type ClaimView, type ExperimentView } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EvidenceTable from "./EvidenceTable.svelte";

  type Props = {
    experiment: ExperimentView;
    claims: ClaimView[];
    /** The second analyst's verdict on the hypothesis, as "Claude: supported". */
    secondVerdict?: string;
    /** Show the experiment's name above it (when a hypothesis has several). */
    named?: boolean;
    onresult: (text: string, failed: boolean) => void;
  };
  let { experiment, claims, secondVerdict, named = false, onresult }: Props = $props();

  let asking = $state(false);

  async function askSecond() {
    asking = true;
    const error = await act(() => commands.findingsSecondOpinion(experiment.cardId));
    asking = false;
    onresult(error ?? `A second analyst is analysing ${experiment.title}. It takes a few minutes.`, error !== undefined);
  }

  function openCard() {
    void act(() => commands.selectCard(experiment.cardId));
  }

  type Step = { label: string; value: string; detail: string; tone: string };
  const steps = $derived.by((): Step[] => {
    const plan = experiment.plan;
    const planStep: Step = !plan
      ? { label: "PLAN", value: experiment.planRequired ? "Not reviewed yet" : "No plan review", detail: experiment.planRequired ? "Needed before the full run" : "Plan review is off for this project", tone: experiment.planRequired ? "text-warning" : "text-muted" }
      : {
          label: "PLAN",
          value: `Review ${String(plan.number).padStart(3, "0")} ${plan.outcome === "passed" ? "passed" : plan.outcome === "failed" ? "failed" : "could not run"}`,
          detail: plan.current ? (plan.findings[0] ?? "of the current config and run script") : "The config changed since; it needs reviewing again",
          tone: plan.outcome === "passed" && plan.current ? "text-success" : plan.outcome === "failed" ? "text-danger" : "text-warning",
        };
    const check = experiment.check;
    const second = experiment.second;
    return [
      planStep,
      { label: "TRIED", value: experiment.tried.text, detail: experiment.tried.failed ? "Failed runs count: every one is listed" : "Every full run counts", tone: "text-text" },
      check
        ? { label: "CHECKED", value: `Check ${String(check.number).padStart(3, "0")} ${check.passed ? "passed" : "failed"}`, detail: check.detail, tone: check.passed ? "text-success" : "text-danger" }
        : { label: "CHECKED", value: "Not checked yet", detail: experiment.status, tone: "text-muted" },
      experiment.secondRunning
        ? { label: "SECOND ANALYST", value: "Analysing…", detail: "A few minutes", tone: "text-info" }
        : second
          ? { label: "SECOND ANALYST", value: secondVerdict ?? second.analyst, detail: `agrees on ${second.agreeing} of ${second.claims} claims`, tone: second.agreeing === second.claims ? "text-success" : "text-warning" }
          : { label: "SECOND ANALYST", value: "Not asked", detail: "Another model computes the claims from the raw runs", tone: "text-muted" },
    ];
  });

  const failedPlan = $derived(experiment.plan?.outcome === "failed" && experiment.plan.current ? experiment.plan : null);
</script>

<div class="flex flex-col gap-3">
  {#if named}
    <button type="button" class="inline-flex w-fit items-center gap-1 text-[12.5px] font-medium hover:text-accent" onclick={openCard}>
      {experiment.title}<ArrowUpRight size={13} />
      <span class="font-normal text-muted">· {experiment.status}</span>
    </button>
  {/if}
  <div class="grid grid-cols-2 gap-2.5 @3xl:grid-cols-4">
    {#each steps as step (step.label)}
      <div class="min-w-0 rounded-lg bg-surface-2 px-3 py-2.5">
        <p class="text-[11px] font-medium text-muted">{step.label}</p>
        <p class="truncate text-[12.5px] font-medium {step.tone}" title={step.value}>{step.value}</p>
        <p class="truncate text-[11.5px] text-muted" title={step.detail}>{step.detail}</p>
      </div>
    {/each}
  </div>

  {#if failedPlan}
    <div class="flex items-start gap-3 rounded-lg bg-danger/10 px-3 py-2.5" role="alert">
      <div class="min-w-0 flex-1">
        <p class="text-[12.5px] font-medium text-danger">Plan review {String(failedPlan.number).padStart(3, "0")} failed, so the full run is held</p>
        {#each failedPlan.findings as finding (finding)}<p class="text-[12px] leading-relaxed">{finding}</p>{/each}
      </div>
    </div>
  {/if}

  {#if experiment.secondError}
    <p role="alert" class="selectable rounded-md bg-danger/10 px-3 py-2 text-[12px] text-danger">The second analysis could not run: {experiment.secondError}</p>
  {/if}
  {#if experiment.problem}
    <p role="alert" class="selectable rounded-md bg-danger/10 px-3 py-2 text-[12px] text-danger">{experiment.problem}</p>
  {/if}

  {#if claims.length > 0}
    <EvidenceTable {claims} {experiment} {onresult} />
  {:else}
    <p class="text-[12px] text-muted">No claims yet. They appear here once its result.md states them.</p>
  {/if}

  <div class="flex flex-wrap items-center gap-2">
    <p class="min-w-0 flex-1 text-[11.5px] leading-relaxed text-muted">
      {#if experiment.second}{experiment.second.conclusion}{:else}The second analyst reads the plan and the raw runs, not this analysis, and computes each claim itself.{/if}
    </p>
    <Button size="sm" busy={asking || experiment.secondRunning} disabled={experiment.claims.length === 0} onclick={askSecond}>
      {experiment.second ? "Ask the second analyst again" : "Ask a second analyst"}
    </Button>
    {#if !named}<Button size="sm" variant="ghost" onclick={openCard}>Open the substep <ArrowUpRight size={13} /></Button>{/if}
  </div>
</div>
