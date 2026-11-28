<script lang="ts">
  // Claude's usage windows as two small meters, amber then red as they fill.
  import type { UsageChip } from "$lib/ipc/bindings";
  import { formatPercent, usageLevel } from "./format";

  let { usage }: { usage: UsageChip } = $props();

  const windows = $derived([
    { name: "5 h", long: "5-hour", value: usage.fiveHour },
    { name: "7 d", long: "7-day", value: usage.sevenDay },
  ]);
  const fill = { low: "bg-accent", high: "bg-warning", full: "bg-danger" };
  const text = { low: "text-muted", high: "text-warning", full: "text-danger" };
  const hover = $derived(
    `Claude usage limits: ${windows.map((w) => `${formatPercent(w.value)} of the ${w.long} window`).join(", ")}`,
  );
</script>

<div class="flex shrink-0 items-center gap-2.5 px-2 text-[12px]" title={hover} aria-label={hover} role="img">
  <span class="hidden text-faint min-[1080px]:inline">Usage</span>
  {#each windows as w (w.name)}
    {@const level = usageLevel(w.value)}
    <span class="flex items-center gap-1.5 tabular-nums">
      <span class="text-faint">{w.name}</span>
      <span class="h-1 w-8 overflow-hidden rounded-full bg-surface-3">
        <span class="block h-full rounded-full transition-[width] duration-500 {fill[level]}" style:width={formatPercent(w.value ?? 0)}></span>
      </span>
      <span class={text[level]}>{formatPercent(w.value)}</span>
    </span>
  {/each}
</div>
