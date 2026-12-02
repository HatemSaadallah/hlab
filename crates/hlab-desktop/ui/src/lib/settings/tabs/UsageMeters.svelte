<script lang="ts">
  // Claude plan usage as two rings, from the latest session that reported it.
  import { Gauge } from "@lucide/svelte";
  import { commands, type ClaudeUsage } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { toneText } from "$lib/ui/tone";
  import { exactTime, percent, untilText, usageTone } from "../format";

  const usage = new Live(() => commands.settingsUsage());
  const radius = 26;
  const circumference = 2 * Math.PI * radius;

  function meters(data: ClaudeUsage) {
    return [
      { label: "5-hour window", fraction: data.fiveHour },
      { label: "7-day window", fraction: data.sevenDay },
    ].filter((meter): meter is { label: string; fraction: number } => meter.fraction !== null);
  }
</script>

{#if usage.loading}
  <Skeleton class="h-20 w-full" />
{:else if usage.error}
  <p class="text-[12.5px] text-danger">{usage.error}</p>
{:else if !usage.data}
  <div class="flex items-center gap-3 rounded-lg border border-dashed border-line px-3.5 py-3 text-[12.5px] text-muted">
    <Gauge size={16} class="shrink-0 text-faint" />
    Usage appears here once a Claude session reports its limits.
  </div>
{:else}
  {@const data = usage.data}
  <div class="flex flex-wrap items-center gap-6 rounded-lg border border-line bg-surface-2/40 px-4 py-3">
    {#each meters(data) as meter (meter.label)}
      <div class="flex items-center gap-3">
        <svg width="64" height="64" viewBox="0 0 64 64" role="img" aria-label="{meter.label}: {percent(meter.fraction)} used">
          <circle cx="32" cy="32" r={radius} fill="none" stroke-width="6" class="stroke-surface-3" />
          <circle
            cx="32"
            cy="32"
            r={radius}
            fill="none"
            stroke-width="6"
            stroke-linecap="round"
            stroke="currentColor"
            class="{toneText[usageTone(meter.fraction)]} origin-center -rotate-90 transition-[stroke-dashoffset] duration-500"
            stroke-dasharray={circumference}
            stroke-dashoffset={circumference * (1 - meter.fraction)}
          />
          <text x="32" y="36" text-anchor="middle" class="fill-text text-[12px] font-semibold tabular-nums">{percent(meter.fraction)}</text>
        </svg>
        <span class="text-[12.5px] text-muted">{meter.label}</span>
      </div>
    {:else}
      <p class="text-[12.5px] text-muted">Claude has not reported how much of the limits is used yet.</p>
    {/each}
    {#if data.resetsAt}
      <p class="ml-auto text-[12.5px] text-muted" title={exactTime(data.resetsAt)}>
        {data.state === "rejected" ? "Limit reached. " : ""}Resets {untilText(data.resetsAt)}
      </p>
    {/if}
  </div>
{/if}
