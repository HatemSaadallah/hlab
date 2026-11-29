<script lang="ts">
  // Hugging Face as compute: who pays and how, the spending rules, the hardware Jobs
  // offers with its prices, and the account's jobs with what they cost.
  import { ExternalLink, Info } from "@lucide/svelte";
  import { commands, type HfComputeView } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import Panel from "$lib/ui/Panel.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { toneText } from "$lib/ui/tone";
  import { openLink } from "./actions";
  import { clock } from "./clock.svelte";
  import { ago, tone } from "./format";
  import { dollars, hours, periodEnd } from "./hf";
  import { useTab } from "./tab";

  let { compute }: { compute: HfComputeView } = $props();
  const tab = useTab();

  let flavor = $state("");
  let askAbove = $state<number | null>(0);
  let stopAt = $state<number | null>(0);
  let saving = $state(false);
  let cancelling = $state<string | null>(null);
  let showCpu = $state(false);

  // The form starts from what is saved, and again whenever the saved rules change.
  $effect(() => {
    flavor = compute.rules.defaultFlavor;
    askAbove = compute.rules.askAboveUsd;
    stopAt = compute.rules.stopAtUsd;
  });

  const changed = $derived(
    flavor !== compute.rules.defaultFlavor || askAbove !== compute.rules.askAboveUsd || stopAt !== compute.rules.stopAtUsd,
  );
  const shown = $derived(compute.hardware.filter((item) => item.gpu || showCpu));
  const period = $derived(periodEnd(compute.plan.periodEnd, clock.now));

  async function save() {
    saving = true;
    const result = await commands.hfSaveRules(flavor, askAbove ?? 0, stopAt ?? 0);
    saving = false;
    tab.flash(result.status === "ok" ? "Saved the spending rules." : result.error, result.status === "error");
  }

  async function cancel(jobId: string) {
    cancelling = jobId;
    const result = await commands.hfCancelJob(compute.namespace, jobId);
    cancelling = null;
    tab.flash(result.status === "ok" ? "Cancelled the job." : result.error, result.status === "error");
  }

  async function open(url: string) {
    const problem = await openLink(url);
    if (problem) tab.flash(problem, true);
  }

  const field = "h-8 rounded-md border border-line-strong bg-surface-2 px-2 text-[12.5px] tabular-nums outline-none focus:border-accent/60";
</script>

<div class="grid gap-4 @[880px]:grid-cols-2">
  <Panel title="Account and credits">
    {#snippet actions()}<Button size="sm" onclick={() => open(compute.plan.billingUrl)}>Billing <ExternalLink size={12} /></Button>{/snippet}
    <div class="grid grid-cols-3 gap-2.5">
      {#each [["Plan", compute.plan.pro ? "PRO" : "Free", compute.plan.prepaid ? "Prepaid credits" : "Billed afterwards"], ["Jobs bill to", compute.plan.canPay ? "You" : "No one", compute.plan.orgsCannotPay.length > 0 ? `${compute.plan.orgsCannotPay.join(", ")} cannot pay` : ""], ["Period ends", period.date, period.left]] as [label, value, note] (label)}
        <div class="rounded-lg bg-surface-2 px-3 py-2.5">
          <p class="text-[11.5px] text-faint">{label}</p>
          <p class="text-[16px] font-semibold">{value}</p>
          {#if note}<p class="mt-0.5 text-[11px] text-muted">{note}</p>{/if}
        </div>
      {/each}
    </div>
    {#if !compute.plan.canPay}
      <p role="alert" class="mt-3 text-[12.5px] text-warning">{compute.plan.billsTo}</p>
    {/if}
    <p class="mt-3 flex items-start gap-2 rounded-lg border border-info/30 bg-info/8 px-3 py-2 text-[12px] text-muted">
      <Info size={14} class="mt-0.5 shrink-0 text-info" />
      <span>Hugging Face shows your credit balance only on its Billing page. The jobs below have cost {dollars(compute.jobsCostUsd)} where their running time is known.</span>
    </p>
  </Panel>

  <Panel title="Spending rules" subtitle="For jobs Assay's agents start">
    <div class="space-y-3 text-[12.5px]">
      <label class="flex items-center gap-3">
        <span class="flex-1"><span class="block font-medium">Default GPU</span><span class="text-[11.5px] text-muted">Used when an agent does not name one.</span></span>
        <select class={field} bind:value={flavor} aria-label="Default GPU">
          {#each compute.hardware as item (item.name)}<option value={item.name}>{item.label} · {dollars(item.usdPerHour)}/h</option>{/each}
        </select>
      </label>
      <label class="flex items-center gap-3">
        <span class="flex-1"><span class="block font-medium">Ask me before a run that may cost more than</span><span class="text-[11.5px] text-muted">The agent asks with its estimate; you approve or pick a cheaper GPU.</span></span>
        <span class="flex items-center gap-1">$<input class="{field} w-20" type="number" min="1" step="1" bind:value={askAbove} aria-label="Ask above, in dollars" /></span>
      </label>
      <label class="flex items-center gap-3">
        <span class="flex-1"><span class="block font-medium">Stop a run when it has cost</span><span class="text-[11.5px] text-muted">Assay cancels it and tells its agent.</span></span>
        <span class="flex items-center gap-1">$<input class="{field} w-20" type="number" min="1" step="1" bind:value={stopAt} aria-label="Stop at, in dollars" /></span>
      </label>
      {#if compute.rules.problem}<p role="alert" class="text-[12px] text-danger">{compute.rules.problem}</p>{/if}
      <div class="flex justify-end"><Button size="sm" variant="primary" disabled={!changed || Boolean(compute.rules.problem)} busy={saving} onclick={save}>Save rules</Button></div>
    </div>
  </Panel>
</div>

<Panel title="GPUs you can train on" subtitle="Billed per minute while a job starts or runs">
  {#snippet actions()}
    <label class="flex items-center gap-2 text-[12px] text-muted"><input type="checkbox" bind:checked={showCpu} /> Show CPU-only</label>
  {/snippet}
  <table class="w-full text-left text-[12.5px]">
    <thead class="text-[11.5px] text-faint">
      <tr><th class="py-1.5 font-semibold">GPU</th><th class="font-semibold">Hardware</th><th class="font-semibold">CPU and memory</th><th class="text-right font-semibold">Price / hour</th></tr>
    </thead>
    <tbody>
      {#each shown as item (item.name)}
        <tr class="border-t border-line {item.name === compute.rules.defaultFlavor ? 'bg-accent/6' : ''}">
          <td class="py-2 font-medium">{item.label}{#if item.name === compute.rules.defaultFlavor}<span class="ml-2 text-[11px] text-accent">default</span>{/if}</td>
          <td class="text-muted">{item.accelerator ?? "CPU only"}</td>
          <td class="text-muted">{item.cpu} · {item.ram}</td>
          <td class="text-right tabular-nums">{dollars(item.usdPerHour)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</Panel>

<Panel title="Jobs" subtitle={compute.jobs.length > 0 ? `${compute.jobs.length} on ${compute.namespace}` : undefined}>
  {#if compute.jobs.length === 0}
    <p class="text-[12.5px] text-muted">No jobs yet on {compute.namespace}.</p>
  {:else}
    <ul class="space-y-2">
      {#each compute.jobs as job (job.id)}
        <li class="flex items-center gap-3 rounded-lg bg-surface-2 px-3 py-2.5">
          <StatusDot tone={tone[job.tone]} pulse={job.active} />
          <div class="min-w-0 flex-1">
            <button type="button" class="block max-w-full truncate text-left text-[13px] font-medium hover:text-accent" title="Open the job on Hugging Face" onclick={() => open(job.url)}>{job.name}</button>
            <p class="text-[11.5px] text-muted">
              {job.flavor}{#if job.cardId} · <button type="button" class="text-accent hover:underline" onclick={() => tab.openCard(job.cardId!)}>{job.cardId}</button>{/if}{#if job.created} · {ago(job.created, clock.now)}{/if}
            </p>
          </div>
          <span class="text-[12px] {toneText[tone[job.tone]]}">{job.stageLabel}</span>
          <span class="w-16 text-right text-[12px] text-muted tabular-nums">{job.runningSecs !== null ? hours(job.runningSecs) : "—"}</span>
          <span class="w-14 text-right text-[12.5px] font-semibold tabular-nums">{dollars(job.costUsd)}</span>
          {#if job.active}<Button size="sm" busy={cancelling === job.id} onclick={() => cancel(job.id)}>Cancel</Button>{/if}
        </li>
      {/each}
    </ul>
  {/if}
</Panel>
