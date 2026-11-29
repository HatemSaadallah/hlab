<script lang="ts">
  // One run: where and how it ran, how it ended, and (opened) its measurements.
  import { ChevronRight, FolderOpen, History, ShieldAlert } from "@lucide/svelte";
  import { commands, type RunCard } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { ago, clock, exact, span } from "./format";
  import { runStatus } from "./look";
  import MetricTables from "./MetricTables.svelte";
  import RunCharts from "./RunCharts.svelte";

  type Props = { run: RunCard; cardId: string; open: boolean; now: number; ontoggle: () => void };
  let { run, cardId, open, now, ontoggle }: Props = $props();

  let view = $state<"values" | "charts">("values");
  let error = $state<string>();
  const look = $derived(runStatus[run.status]);
  const took = $derived(run.started === null ? null : (run.ended ?? now) - run.started);
  const hasMetrics = $derived(run.metrics.length > 0);

  let reason = $state("");
  let accepting = $state(false);

  async function accept() {
    accepting = true;
    error = await act(() => commands.acceptRunFiles(cardId, run.run, reason));
    accepting = false;
    if (!error) reason = "";
  }

  async function openFolder() {
    error = await act(() => commands.openRunFolder(cardId, run.run));
  }
</script>

<article class="rounded-panel border border-line bg-surface shadow-panel" aria-label="Run {run.run}">
  <header class="flex items-center gap-3 px-4 py-3">
    <button type="button" class="flex min-w-0 flex-1 items-center gap-3 text-left" aria-expanded={open} onclick={ontoggle}>
      <ChevronRight size={15} class="shrink-0 text-faint transition-transform duration-150 {open ? 'rotate-90' : ''}" />
      <span class="font-mono text-[15px] font-semibold">{run.run}</span>
      <Badge>{run.kind}</Badge>
      <Badge tone={look.tone}><StatusDot tone={look.tone} pulse={look.pulse} />{run.statusLabel}</Badge>
      <Badge tone={run.superseded ? "warning" : "neutral"}>
        <span title="The workflow revision this run was started under">Revision {run.workflowRevision}</span>
      </Badge>
      {#if run.started !== null}
        <span class="ml-auto hidden truncate text-[12px] text-muted tabular-nums sm:block">
          <span title={exact(run.started)}>{ago(run.started, now)}</span>{#if took !== null}{" · "}{run.status === "running" ? "running for" : "took"} {span(took)}{/if}
        </span>
      {/if}
    </button>
    <Button variant="ghost" size="sm" onclick={openFolder} title="Show {run.folder} in the file manager"><FolderOpen size={14} />Folder</Button>
  </header>

  {#if run.superseded}
    <p role="note" class="flex items-start gap-2 border-t border-warning/30 bg-warning/10 px-4 py-2 text-[12.5px] leading-relaxed">
      <History size={14} class="mt-0.5 shrink-0 text-warning" /><span>{run.superseded}</span>
    </p>
  {/if}

  {#if run.changedFiles.length > 0}
    <div role="alert" class="space-y-2 border-t border-danger/30 bg-danger/8 px-4 py-2.5 text-[12.5px]">
      <p class="flex items-start gap-2">
        <ShieldAlert size={14} class="mt-0.5 shrink-0 text-danger" />
        <span><span class="font-medium">{run.changedFiles.join(", ")} changed after this run ended.</span> Its results back no claim until you accept the new files, for example metrics recovered from a running job.</span>
      </p>
      <div class="flex items-center gap-2 pl-6">
        <input class="h-8 min-w-0 flex-1 rounded-md border border-line-strong bg-surface-2 px-2 outline-none focus:border-accent/60" placeholder="Why these files can be trusted" bind:value={reason} aria-label="Why these files can be trusted" />
        <Button size="sm" disabled={!reason.trim()} busy={accepting} onclick={accept}>Accept these files</Button>
      </div>
    </div>
  {/if}

  <dl class="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-x-6 gap-y-2.5 border-t border-line px-4 py-3 text-[12.5px]">
    <div class="min-w-0">
      <dt class="text-[11.5px] text-faint">Ran on</dt>
      <dd class="truncate" title={run.targetKind ?? undefined}>
        {run.targetLabel ?? run.target}{#if run.targetLabel}<span class="text-muted">{" · "}{run.target}</span>{/if}
      </dd>
      {#if run.targetKind}<dd class="text-[11.5px] text-muted">{run.targetKind}</dd>{/if}
    </div>
    <div>
      <dt class="text-[11.5px] text-faint">Started</dt>
      <dd class="tabular-nums" title={exact(run.started)}>
        {clock(run.started)}{#if run.started !== null}{" "}<span class="text-muted">({ago(run.started, now)})</span>{/if}
      </dd>
    </div>
    <div>
      <dt class="text-[11.5px] text-faint">{run.ended === null ? "Running for" : "Ended"}</dt>
      {#if run.ended !== null}
        <dd class="tabular-nums" title={exact(run.ended)}>
          {clock(run.ended)}{#if took !== null}{" "}<span class="text-muted">after {span(took)}</span>{/if}
        </dd>
      {:else}
        <dd class="tabular-nums">{took !== null ? span(took) : "—"}</dd>
      {/if}
    </div>
    {#if run.jobId}
      <div><dt class="text-[11.5px] text-faint">Slurm job</dt><dd class="selectable font-mono text-[12px]">{run.jobId}</dd></div>
    {/if}
    {#if run.epoch !== null}
      <div><dt class="text-[11.5px] text-faint">Progress</dt><dd class="tabular-nums">Epoch {run.epoch}</dd></div>
    {/if}
    {#if run.codeVersion}
      <div class="min-w-0"><dt class="text-[11.5px] text-faint">Code</dt><dd class="selectable truncate font-mono text-[12px]" title={run.codeVersion}>{run.codeVersion}</dd></div>
    {/if}
    {#if run.gpu}
      <div class="min-w-0"><dt class="text-[11.5px] text-faint">GPU</dt><dd class="truncate" title={run.gpu}>{run.gpu}</dd></div>
    {/if}
  </dl>

  {#if error}<p role="alert" class="mx-4 mb-3 rounded-md bg-danger/10 px-2 py-1.5 text-[12px] text-danger">{error}</p>{/if}

  {#if open}
    <div class="border-t border-line px-4 py-3">
      {#if run.metricsError}
        <p class="text-[12.5px] text-danger" role="alert">{run.metricsError}</p>
      {:else if !hasMetrics}
        <p class="text-[12.5px] text-muted">This run has not logged any measurements{run.status === "running" ? " yet" : ""}.</p>
      {:else}
        <div class="mb-3 flex items-center gap-3">
          <div role="tablist" aria-label="Measurements of {run.run}" class="flex gap-1 rounded-lg border border-line bg-surface-2 p-0.5">
            {#each [{ id: "values", label: "Values" }, { id: "charts", label: "Charts" }] as tab (tab.id)}
              <button
                type="button"
                role="tab"
                aria-selected={view === tab.id}
                disabled={tab.id === "charts" && !run.chartable}
                title={tab.id === "charts" && !run.chartable ? "Nothing was logged more than once" : undefined}
                class="h-7 rounded-md px-2.5 text-[12.5px] font-medium disabled:opacity-40 {view === tab.id ? 'bg-surface-3 text-text' : 'text-muted hover:text-text'}"
                onclick={() => (view = tab.id as "values" | "charts")}
              >{tab.label}</button>
            {/each}
          </div>
          <span class="text-[12px] text-faint tabular-nums">{run.metricRows} logged rows</span>
        </div>
        {#if view === "values"}<MetricTables groups={run.metrics} />{:else}<RunCharts {cardId} run={run.run} />{/if}
      {/if}
    </div>
  {/if}
</article>
