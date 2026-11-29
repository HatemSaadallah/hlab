<script lang="ts">
  // Runs going somewhere as two small circles: green for running, yellow for waiting in a
  // Slurm queue. A zero count shows no circle.
  import { runSummary } from "./format";

  let { running, waiting, size = "md" }: { running: number; waiting: number; size?: "sm" | "md" } = $props();

  const label = $derived(runSummary(running, waiting));
  const circle = $derived(
    `grid place-items-center rounded-full font-semibold leading-none tabular-nums text-surface ${size === "sm" ? "h-4 min-w-4 px-1 text-[10px]" : "h-[18px] min-w-[18px] px-1 text-[11px]"}`,
  );
</script>

{#if running > 0 || waiting > 0}
  <span class="inline-flex items-center gap-0.5" role="img" aria-label={label} title={label}>
    {#if running > 0}<span class="{circle} bg-success">{running}</span>{/if}
    {#if waiting > 0}<span class="{circle} bg-warning">{waiting}</span>{/if}
  </span>
{/if}
