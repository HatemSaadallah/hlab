<script lang="ts">
  // The Findings tab: what the study has shown so far, each hypothesis with the
  // experiments that test it and the evidence behind every claim.
  import { FlaskConical, FolderOpen } from "@lucide/svelte";
  import LoadError from "$lib/history/LoadError.svelte";
  import { commands } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import ExperimentBlock from "./ExperimentBlock.svelte";
  import HypothesisCard from "./HypothesisCard.svelte";
  import { openAtFirst, unlinkedClaims } from "./look";

  const findings = new Live(() => commands.findings());
  const view = $derived(findings.data);

  // Which hypotheses are open: those needing a look start open; the researcher's
  // choices then stick while the tab is open.
  let toggled = $state<Record<string, boolean>>({});
  const firstOpen = $derived(view ? openAtFirst(view.hypotheses, view.experiments) : []);
  function isOpen(id: string): boolean {
    return toggled[id] ?? firstOpen.includes(id);
  }

  const known = $derived(view?.hypotheses.map((hypothesis) => hypothesis.id) ?? []);
  const loose = $derived(
    view?.experiments
      .map((experiment) => ({ experiment, claims: unlinkedClaims(experiment, known) }))
      .filter(({ experiment, claims }) => claims.length > 0 || experiment.tests.length === 0) ?? [],
  );

  let notice = $state<{ text: string; failed: boolean } | null>(null);
  function report(text: string, failed: boolean) {
    notice = { text, failed };
    void findings.refresh();
  }

  let exporting = $state(false);
  let packaging = $state(false);
  async function exportClaims() {
    exporting = true;
    const result = await commands.findingsExportClaims();
    exporting = false;
    report(result.status === "ok" ? result.data : result.error, result.status !== "ok");
  }
  async function makePackage() {
    packaging = true;
    const result = await commands.findingsPackage();
    packaging = false;
    report(result.status === "ok" ? result.data : result.error, result.status !== "ok");
  }

  const tiles = $derived.by(() => {
    if (!view) return [];
    const s = view.summary;
    return [
      { label: "Hypotheses", value: String(s.hypotheses), detail: `${s.supported} supported · ${s.refuted} refuted · ${s.open} open`, tone: "" },
      { label: "Claims", value: String(s.claims), detail: `${s.holding} hold · ${s.signed} signed off by you`, tone: "" },
      {
        label: "Second analysis",
        value: s.compared ? `${s.agreeing} of ${s.compared} agree` : "None yet",
        detail: s.compared === s.agreeing ? "Another model computes the claims itself" : `${s.compared - s.agreeing} differ`,
        tone: s.compared > s.agreeing ? "text-warning" : "",
      },
      {
        label: "Plan reviews",
        value: `${s.plansPassed} passed`,
        detail: s.plansFailed ? `${s.plansFailed} failed: a full run waits on a fix` : "Before compute is spent",
        tone: "",
      },
    ];
  });
</script>

{#if findings.loading}
  <div class="space-y-3 p-5" aria-busy="true">
    <Skeleton class="h-6 w-40" />
    <Skeleton class="h-20 w-full" />
    <Skeleton class="h-56 w-full" />
  </div>
{:else if findings.error && !view}
  <LoadError what="the findings" error={findings.error} onretry={() => findings.refresh()} />
{:else if !view?.hasProject}
  <EmptyState icon={FolderOpen} title="No research project open" detail="Open a project to see what it has found." />
{:else}
  <div class="@container flex flex-col gap-4 px-5 pt-4 pb-8">
    <header class="flex flex-wrap items-center gap-3">
      <div class="min-w-0 flex-1">
        <h2 class="text-[15px] font-semibold tracking-tight">Findings</h2>
        <p class="text-[12px] text-muted">What the study has shown so far: each hypothesis, how it was tested and the numbers behind it.</p>
      </div>
      <Button size="sm" busy={packaging} onclick={makePackage}>Reproducibility package</Button>
      <Button size="sm" busy={exporting} onclick={exportClaims}>Export claims for LaTeX</Button>
    </header>

    {#if notice}
      <p role="status" class="selectable rounded-md px-3 py-2 text-[12.5px] {notice.failed ? 'bg-danger/10 text-danger' : 'bg-surface-2 text-muted'}">{notice.text}</p>
    {/if}

    <div class="grid grid-cols-2 gap-3 @3xl:grid-cols-4">
      {#each tiles as tile (tile.label)}
        <div class="rounded-panel border border-line bg-surface px-3.5 py-3">
          <p class="text-[11.5px] text-muted">{tile.label}</p>
          <p class="text-[17px] font-semibold {tile.tone}">{tile.value}</p>
          <p class="text-[11.5px] text-muted">{tile.detail}</p>
        </div>
      {/each}
    </div>

    {#if view.hypotheses.length === 0 && view.experiments.length === 0}
      <EmptyState
        icon={FlaskConical}
        title="Nothing found yet"
        detail="Hypotheses come from a table in the project's plan with an ID and a Hypothesis column. Evidence appears as experiments state claims."
      />
    {/if}

    {#each view.hypotheses as hypothesis (hypothesis.id)}
      <HypothesisCard
        {hypothesis}
        experiments={view.experiments}
        open={isOpen(hypothesis.id)}
        ontoggle={() => (toggled[hypothesis.id] = !isOpen(hypothesis.id))}
        onresult={report}
      />
    {/each}

    {#if loose.length > 0}
      <h3 class="mt-2 text-[11px] font-semibold tracking-wider text-faint uppercase">Experiments and claims not linked to a hypothesis</h3>
      {#each loose as { experiment, claims } (experiment.cardId)}
        <section class="rounded-panel border border-line bg-surface px-4 py-3.5" aria-label={experiment.title}>
          <ExperimentBlock {experiment} {claims} named onresult={report} />
        </section>
      {/each}
    {/if}

    <p class="text-[11.5px] text-muted">
      {#if view.sources.length}Hypotheses are read from {view.sources.join(", ")}.{/if}
      Verdicts come from each result.md (the agent's call), next to the second analyst's. Only you can sign off; agents cannot. A claim whose value or run changes after you sign it needs signing again.
    </p>
  </div>
{/if}

