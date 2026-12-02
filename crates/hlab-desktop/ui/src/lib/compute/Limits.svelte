<script lang="ts">
  // The account's QoS limits as meters, its fair-share, and the other accounts on this
  // cluster, whose own limits add to what can run.
  import { Gauge, Users } from "@lucide/svelte";
  import type { LimitsView, SiblingView } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import Panel from "$lib/ui/Panel.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import Tooltip from "$lib/ui/Tooltip.svelte";
  import { toneText } from "$lib/ui/tone";
  import Bar from "./Bar.svelte";
  import { tone } from "./format";
  import { useTab } from "./tab";

  let { limits, siblings }: { limits: LimitsView | null; siblings: SiblingView[] } = $props();
  const tab = useTab();
</script>

<Panel title="Your limits" subtitle={limits ? `What QoS ${limits.qos} lets this account use at once` : undefined}>
  {#snippet actions()}
    {#if limits}<Badge tone="info"><Gauge size={11} /> QoS {limits.qos}</Badge>{/if}
  {/snippet}
  {#if limits}
    <div class="grid grid-cols-2 gap-x-6 gap-y-4 @3xl:grid-cols-4">
      {#each limits.meters as meter (meter.label)}
        <div class="space-y-1.5">
          <p class="text-[12px] text-muted">{meter.label}</p>
          <p class="text-[13.5px] font-medium tabular-nums">
            <span class={toneText[tone[meter.tone]]}>{meter.used}</span>
            <span class="text-muted">of {meter.max ?? "no limit"}</span>
            <span class="text-[12px] font-normal text-faint">in use</span>
          </p>
          {#if meter.max != null}
            <Bar share={meter.max > 0 ? meter.used / meter.max : 1} tone={meter.tone} label="{meter.label} in use" />
          {/if}
        </div>
      {/each}
      <div class="space-y-1.5">
        <p class="text-[12px] text-muted">Longest job</p>
        <p class="text-[13.5px] font-medium">{limits.wallTime}</p>
      </div>
    </div>
    {#if limits.fairshare != null}
      <div class="mt-4 flex items-start gap-2 border-t border-line pt-3 text-[12px]">
        <Tooltip text="Slurm's fair-share, from 0 to 1. The more an account used the cluster lately, the lower it is and the later its jobs start.">
          <span class="cursor-help text-muted underline decoration-dotted underline-offset-2">Fair-share</span>
        </Tooltip>
        <span class="font-medium tabular-nums {limits.fairshareNote ? 'text-warning' : ''}">{limits.fairshare.toFixed(3)}</span>
        {#if limits.fairshareNote}<span class="text-warning">{limits.fairshareNote}</span>{/if}
      </div>
    {/if}
  {:else}
    <p class="text-[12.5px] text-muted">The cluster did not report limits for this account.</p>
  {/if}

  {#if siblings.length > 0}
    <div class="mt-4 flex flex-wrap items-center gap-2 border-t border-line pt-3">
      <span class="flex items-center gap-1.5 text-[12px] text-muted"><Users size={13} /> Also on this cluster</span>
      {#each siblings as sibling (sibling.key)}
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-full border border-line bg-surface-2 px-2.5 py-1 text-[12px] hover:border-accent/50 hover:bg-surface-3"
          onclick={() => tab.select(sibling.key)}
          title="Show {sibling.label}"
        >
          <StatusDot tone={sibling.state === "ready" ? "success" : sibling.state === "reading" ? "info" : "neutral"} pulse={sibling.state === "reading"} />
          <span class="font-medium">{sibling.label}</span>
          <span class="text-muted tabular-nums">{sibling.summary}</span>
        </button>
      {/each}
    </div>
  {/if}
</Panel>
