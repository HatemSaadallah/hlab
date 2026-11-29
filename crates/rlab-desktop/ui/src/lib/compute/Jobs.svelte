<script lang="ts">
  // The account's running and waiting jobs (Assay's open their card), cancelling one after
  // asking, and the jobs that finished in the last three days.
  import { ArrowUpRight, ChevronDown, Clock, X } from "@lucide/svelte";
  import { commands, type JobView, type RecentJob } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Panel from "$lib/ui/Panel.svelte";
  import Bar from "./Bar.svelte";
  import Confirm from "./Confirm.svelte";
  import { count } from "./format";
  import { useTab } from "./tab";

  let { name, jobs, recent }: { name: string; jobs: JobView[]; recent: RecentJob[] } = $props();
  const tab = useTab();
  let recentOpen = $state(false);
  let cancelling = $state<JobView | null>(null);
  let asking = $state(false);

  const running = $derived(jobs.filter((job) => job.state === "running").length);
  const waiting = $derived(jobs.filter((job) => job.state === "waiting").length);

  function ask(job: JobView) {
    cancelling = job;
    asking = true;
  }

  function cancel() {
    const job = cancelling;
    asking = false;
    if (job) void tab.run(() => commands.computeCancelJob(name, job.id));
  }
</script>

<Panel title="Your jobs" subtitle={jobs.length > 0 ? `${running} running · ${waiting} waiting` : undefined}>
  {#snippet actions()}
    {#if recent.length > 0}
      <Button size="sm" variant="ghost" aria-expanded={recentOpen} onclick={() => (recentOpen = !recentOpen)}>
        Recent ({recent.length}) <ChevronDown size={13} class="transition-transform {recentOpen ? 'rotate-180' : ''}" />
      </Button>
    {/if}
  {/snippet}
  {#if jobs.length === 0}
    <p class="text-[12.5px] text-muted">No jobs running or waiting. Runs that Assay sends here show up as they start.</p>
  {:else}
    <ul class="-my-1 divide-y divide-line">
      {#each jobs as job (job.id)}
        <li class="flex flex-wrap items-center gap-x-3 gap-y-1.5 py-2.5">
          <Badge tone={job.state === "running" ? "success" : job.state === "waiting" ? "warning" : "neutral"}>{job.stateLabel}</Badge>
          <div class="min-w-[180px] flex-1">
            <p class="flex items-baseline gap-2">
              <span class="truncate text-[13px] font-medium" title={job.name}>{job.name}</span>
              <span class="selectable shrink-0 font-mono text-[11px] text-faint">{job.id}</span>
            </p>
            <p class="mt-0.5 flex flex-wrap items-center gap-x-1.5 text-[12px] text-muted">
              {#if job.cardId && job.cardTitle}
                {@const cardId = job.cardId}
                <button type="button" class="inline-flex items-center gap-0.5 text-accent hover:underline" onclick={() => tab.openCard(cardId)} title="Open this card's playbook">
                  {job.cardTitle} <ArrowUpRight size={12} />
                </button>
              {:else}
                <span class="text-faint">started outside Assay</span>
              {/if}
              {#if job.gpus}<span class="text-faint">·</span><span>{job.gpus}</span>{/if}
              <span class="text-faint">·</span><span class="tabular-nums">{count(job.cpus, "CPU")}</span>
              {#if job.node}<span class="text-faint">·</span><span>on {job.node}</span>{/if}
              {#if job.waitingFor}<span class="text-faint">·</span><span class="text-warning">{job.waitingFor}</span>{/if}
            </p>
          </div>
          {#if job.state === "running"}
            <div class="w-40 shrink-0 space-y-1" title="{job.elapsed} of its {job.timeLimit} limit">
              <p class="flex items-center gap-1 text-[11.5px] text-muted tabular-nums"><Clock size={11} /> {job.elapsed} <span class="text-faint">of {job.timeLimit}</span></p>
              {#if job.timeUsed != null}<Bar share={job.timeUsed} tone={job.timeUsed > 0.9 ? "warn" : "neutral"} label="Time used" />{/if}
            </div>
          {/if}
          <Button size="sm" variant="ghost" onclick={() => ask(job)} aria-label="Cancel job {job.id}"><X size={13} /> Cancel</Button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if recentOpen}
    <div class="mt-3 border-t border-line pt-3">
      <p class="mb-1.5 text-[12px] text-muted">Finished in the last 3 days, newest first</p>
      <ul class="space-y-1">
        {#each recent as job (job.id)}
          <li class="flex items-center gap-2 text-[12.5px]">
            <Badge tone={job.succeeded ? "success" : "danger"}>{job.stateLabel}</Badge>
            <span class="min-w-0 flex-1 truncate" title={job.name}>{job.name}</span>
            <span class="shrink-0 text-[11.5px] text-muted tabular-nums" title={job.resources}>{job.elapsed}</span>
            <span class="selectable shrink-0 font-mono text-[11px] text-faint">{job.id}</span>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
</Panel>

<Confirm
  bind:open={asking}
  title="Cancel job {cancelling?.id ?? ''}?"
  detail="{cancelling?.name ?? 'The job'} stops on the cluster right away. What it wrote so far stays in its folder."
  confirm="Cancel job"
  keep="Keep it"
  onconfirm={cancel}
/>
