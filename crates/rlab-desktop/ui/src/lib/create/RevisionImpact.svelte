<script lang="ts">
  // What a proposed change does beyond the diff: the time left before and after it,
  // running agents and runs it would make obsolete (each can be stopped, after asking),
  // the rule files it adds to, and the substeps held while it is reviewed.
  import { CircleStop, Clock, FileText, PauseCircle, Server, Timer } from "@lucide/svelte";
  import { commands, type ProposedRevision } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import { counted } from "./review";
  import { confirmFirst, toast } from "./state.svelte";

  let { revision }: { revision: ProposedRevision } = $props();

  const estimate = $derived(revision.estimate);
  const obsolete = $derived(revision.obsoleteAgents.length + revision.obsoleteRuns.length);

  function stopAgent(cardId: string, title: string) {
    confirmFirst({
      title: `Stop the agent on “${title}”?`,
      detail: "Its work so far is kept and it does not start again by itself. The change you are reviewing would redo or replace what it is doing.",
      confirmLabel: "Stop the agent",
      danger: true,
      run: () => act(() => commands.agentAction(cardId, { kind: "stop" })),
    });
  }

  function cancelRun(cardId: string, run: string, title: string, target: string) {
    confirmFirst({
      title: `Cancel run ${run} of “${title}”?`,
      detail: `The run on ${target} is stopped now and its partial results are kept in its folder. The change you are reviewing would make its results obsolete.`,
      confirmLabel: "Cancel the run",
      danger: true,
      run: async () => {
        const result = await commands.cancelObsoleteRun(cardId, run);
        if (result.status === "error") return result.error;
        toast(result.data);
        return undefined;
      },
    });
  }
</script>

<div class="@container">
<div class="grid gap-3 @3xl:grid-cols-2">
  <section class="rounded-panel border border-line bg-surface p-4" aria-label="Time left">
    <h3 class="flex items-center gap-2 text-[13px] font-semibold"><Timer size={14} class="text-faint" />Time left</h3>
    {#if estimate}
      <p class="mt-2 text-[15px] font-semibold tabular-nums">{estimate.delta}</p>
      <p class="mt-1 text-[12.5px] text-muted tabular-nums">
        {estimate.now ?? "Nothing"} left now → {estimate.after ?? "nothing"} after the change
      </p>
      {#if estimate.unknown > 0}
        <p class="mt-1 text-[12px] text-faint">{counted(estimate.unknown, "substep")} without an estimate {estimate.unknown === 1 ? "is" : "are"} left out.</p>
      {/if}
      {#if estimate.cluster}
        <p class="mt-2 flex items-start gap-1.5 text-[12.5px] text-muted"><Server size={13} class="mt-0.5 shrink-0 text-faint" />{estimate.cluster}</p>
      {/if}
    {:else}
      <p class="mt-2 text-[12.5px] text-muted">No estimate yet: the planner gave the substeps no times, and none has finished to judge by.</p>
    {/if}
  </section>

  <section class="rounded-panel border bg-surface p-4 {obsolete > 0 ? 'border-warning/45' : 'border-line'}" aria-label="Running work this change makes obsolete">
    <h3 class="flex items-center gap-2 text-[13px] font-semibold"><Clock size={14} class="text-faint" />Running work it makes obsolete</h3>
    {#if obsolete === 0}
      <p class="mt-2 text-[12.5px] text-muted">None. No agent or run is working on a substep this change redoes, replaces or makes out of date.</p>
    {:else}
      <p class="mt-1 text-[12px] text-muted">They keep going unless you stop them.</p>
      <ul class="mt-2 space-y-1.5">
        {#each revision.obsoleteAgents as agent (agent.cardId)}
          <li class="flex items-center gap-2 text-[12.5px]">
            <Badge tone="agent">Agent</Badge>
            <span class="min-w-0 flex-1 truncate" title={agent.title}>{agent.title}</span>
            <span class="shrink-0 text-faint">{agent.changeLabel}</span>
            <Button size="sm" variant="ghost" class="hover:text-danger" onclick={() => stopAgent(agent.cardId, agent.title)}><CircleStop size={13} />Stop</Button>
          </li>
        {/each}
        {#each revision.obsoleteRuns as run (`${run.cardId}/${run.run}`)}
          <li class="flex items-center gap-2 text-[12.5px]">
            <Badge tone="info">Run {run.run}</Badge>
            <span class="min-w-0 flex-1 truncate" title="{run.title} on {run.target}">{run.title} <span class="text-faint">on {run.target}</span></span>
            <span class="shrink-0 text-faint">{run.changeLabel}</span>
            <Button size="sm" variant="ghost" class="hover:text-danger" onclick={() => cancelRun(run.cardId, run.run, run.title, run.target)}><CircleStop size={13} />Cancel</Button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if revision.rules.length > 0}
    <section class="rounded-panel border border-line bg-surface p-4 @3xl:col-span-2" aria-label="Rule changes">
      <h3 class="flex items-center gap-2 text-[13px] font-semibold"><FileText size={14} class="text-faint" />Rule changes</h3>
      <ul class="mt-2 space-y-2.5">
        {#each revision.rules as rule, index (index)}
          <li>
            <p class="text-[12.5px]"><code class="rounded bg-surface-2 px-1.5 py-px font-mono text-[11.5px]">{rule.file}</code> {rule.change}</p>
            <pre class="selectable mt-1.5 overflow-x-auto rounded-md border border-success/25 bg-success/5 px-3 py-2 font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap">{rule.text}</pre>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</div>
</div>

{#if revision.held > 0}
  <p role="note" class="flex items-start gap-2 rounded-lg border border-line bg-surface-2 px-3.5 py-2.5 text-[12.5px] leading-relaxed text-muted">
    <PauseCircle size={14} class="mt-0.5 shrink-0 text-faint" />
    {counted(revision.held, "substep")} that had not started {revision.held === 1 ? "is" : "are"} on hold while you review this change. Approving or discarding it releases {revision.held === 1 ? "it" : "them"}.
  </p>
{/if}
