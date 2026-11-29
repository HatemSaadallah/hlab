<script lang="ts">
  // One hypothesis: what it says and when it counts as supported or falsified, where it
  // stands, and each experiment testing it with its evidence.
  import { ChevronRight } from "@lucide/svelte";
  import type { ExperimentView, HypothesisView } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import { toneDot } from "$lib/ui/tone";
  import ExperimentBlock from "./ExperimentBlock.svelte";
  import { evidenceFor, needsLook, standingLook, verdictLabel } from "./look";

  type Props = {
    hypothesis: HypothesisView;
    experiments: ExperimentView[];
    open: boolean;
    ontoggle: () => void;
    onresult: (text: string, failed: boolean) => void;
  };
  let { hypothesis, experiments, open, ontoggle, onresult }: Props = $props();

  const look = $derived(standingLook[hypothesis.standing]);
  const testing = $derived(experiments.filter((experiment) => hypothesis.cards.includes(experiment.cardId)));
  const claims = $derived(testing.flatMap((experiment) => evidenceFor(experiment, hypothesis.id)));
  const attention = $derived(needsLook(testing, claims));
  const signed = $derived(claims.filter((claim) => claim.signed).length);

  function secondVerdict(cardId: string): string | undefined {
    const found = hypothesis.secondVerdicts.find((verdict) => verdict.cardId === cardId);
    const analyst = testing.find((experiment) => experiment.cardId === cardId)?.second?.analyst.split(" ")[0];
    return found ? `${analyst ?? "Second analyst"}: ${verdictLabel[found.verdict]}` : undefined;
  }

  const summary = $derived.by(() => {
    if (testing.length === 0) return "No experiment names it yet";
    const names = testing.map((experiment) => experiment.title).join(", ");
    const runs = testing.reduce((sum, experiment) => sum + experiment.tried.runs, 0);
    return `${names} · ${runs} full run${runs === 1 ? "" : "s"} · ${claims.length} claim${claims.length === 1 ? "" : "s"}, ${signed} signed off`;
  });
</script>

<section
  class="rounded-panel border bg-surface {attention && open ? 'border-line-strong' : 'border-line'}"
  aria-label="Hypothesis {hypothesis.id}"
>
  <button type="button" class="flex w-full items-start gap-3 px-4 py-3.5 text-left" aria-expanded={open} onclick={ontoggle}>
    <ChevronRight size={15} class="mt-0.5 shrink-0 text-muted transition-transform {open ? 'rotate-90' : ''}" />
    <div class="min-w-0 flex-1">
      <p class="text-[13.5px] font-semibold">
        {hypothesis.id}{hypothesis.note ? ` ${hypothesis.note}` : ""} · {hypothesis.statement}
      </p>
      <p class="mt-0.5 text-[12px] text-muted">{summary}</p>
    </div>
    <Badge tone={look.tone}><span class="size-1.5 rounded-full {toneDot[look.tone]}"></span>{look.label}</Badge>
  </button>

  {#if open}
    <div class="flex flex-col gap-4 border-t border-line px-4 pt-3.5 pb-4">
      {#if hypothesis.supportedIf || hypothesis.falsifiedIf}
        <dl class="grid gap-x-4 gap-y-1 text-[12px] sm:grid-cols-[auto_1fr]">
          {#if hypothesis.supportedIf}<dt class="text-muted">Supported if</dt><dd class="selectable">{hypothesis.supportedIf}</dd>{/if}
          {#if hypothesis.falsifiedIf}<dt class="text-muted">Falsified if</dt><dd class="selectable">{hypothesis.falsifiedIf}</dd>{/if}
        </dl>
      {/if}
      {#if hypothesis.verdicts.length > 0}
        <p class="text-[12px] text-muted">
          Agent's verdict:
          {#each hypothesis.verdicts as verdict, index (verdict.cardId)}
            {index > 0 ? ", " : ""}<span class="text-text">{verdictLabel[verdict.verdict]}</span>{testing.length > 1 ? ` (${testing.find((e) => e.cardId === verdict.cardId)?.title ?? verdict.cardId})` : ""}
          {/each}
        </p>
      {/if}
      {#each testing as experiment (experiment.cardId)}
        <ExperimentBlock
          {experiment}
          claims={evidenceFor(experiment, hypothesis.id)}
          secondVerdict={secondVerdict(experiment.cardId)}
          named={testing.length > 1}
          {onresult}
        />
      {:else}
        <p class="text-[12.5px] text-muted">
          No experiment tests it yet. When an agent's claims name it with <code>tests: {hypothesis.id}</code>, the evidence shows here.
        </p>
      {/each}
      {#if hypothesis.source}<p class="text-[11px] text-faint">Defined in {hypothesis.source}</p>{/if}
    </div>
  {/if}
</section>
