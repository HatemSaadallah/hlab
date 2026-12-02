<script lang="ts">
  // The plan's 5-hour and 7-day usage as two small rings, and when the limit resets.
  import type { UsageView } from "$lib/ipc/bindings";
  import { toneText } from "$lib/ui/tone";
  import { clock } from "./clock.svelte";
  import { clockTime, exactTime, percent, timeLeft } from "./time";
  import { usageTone } from "./tones";

  let { usage }: { usage: UsageView } = $props();

  const meters = $derived(
    [
      { label: "5-hour", fraction: usage.fiveHour },
      { label: "7-day", fraction: usage.sevenDay },
    ].filter((meter): meter is { label: string; fraction: number } => meter.fraction != null),
  );
  const radius = 15;
  const circumference = 2 * Math.PI * radius;
</script>

<div class="flex items-center gap-4">
  {#each meters as meter (meter.label)}
    {@const tone = usageTone(meter.fraction)}
    <div class="flex items-center gap-2" role="meter" aria-label={`${meter.label} usage`} aria-valuenow={Math.round(meter.fraction * 100)} aria-valuemin={0} aria-valuemax={100}>
      <svg viewBox="0 0 36 36" class="size-9 -rotate-90">
        <circle cx="18" cy="18" r={radius} fill="none" stroke="currentColor" stroke-width="3.5" class="text-surface-3" />
        <circle
          cx="18"
          cy="18"
          r={radius}
          fill="none"
          stroke="currentColor"
          stroke-width="3.5"
          stroke-linecap="round"
          stroke-dasharray={circumference}
          stroke-dashoffset={circumference * (1 - Math.min(1, meter.fraction))}
          class="transition-[stroke-dashoffset] duration-500 {toneText[tone]}"
        />
      </svg>
      <div class="leading-tight">
        <p class="text-[13px] font-semibold tabular-nums">{percent(meter.fraction)}</p>
        <p class="text-[11.5px] text-muted">{meter.label}</p>
      </div>
    </div>
  {:else}
    <p class="text-[12px] text-faint">Usage limits have not been reported yet.</p>
  {/each}
  {#if usage.resetsAt != null}
    <p class="ml-auto text-right text-[11.5px] leading-tight text-muted tabular-nums" title={exactTime(usage.resetsAt)}>
      Resets {clockTime(usage.resetsAt)}<br /><span class="text-faint">in {timeLeft(usage.resetsAt, clock.now)}</span>
    </p>
  {/if}
</div>
