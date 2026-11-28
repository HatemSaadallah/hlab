<script lang="ts">
  // The selected substep above its feed: major step, title, status, summary and what it
  // waits for.
  import { CornerDownRight, Hourglass } from "@lucide/svelte";
  import type { SubstepHeader } from "$lib/ipc/bindings";
  import { theme } from "$lib/shell/theme.svelte";
  import StatePill from "./StatePill.svelte";
  import { majorColor } from "./substep";

  let { substep }: { substep: SubstepHeader } = $props();
  const waiting = $derived(substep.waitingOn.length > 0 && substep.status === "waiting");
</script>

<header class="space-y-2">
  <p class="flex items-center gap-1.5 text-[12px] font-medium text-muted">
    <span class="size-2.5 rounded-[3px]" style:background={majorColor(substep.majorIndex, theme.current)}></span>
    {substep.majorTitle}
  </p>
  <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
    <h2 class="selectable text-[17px] leading-snug font-semibold tracking-tight">{substep.title}</h2>
    <StatePill status={substep.status} label={substep.statusLabel} />
  </div>
  {#if substep.summary}
    <p class="selectable max-w-[72ch] text-[13px] leading-relaxed text-muted">{substep.summary}</p>
  {/if}
  {#if waiting}
    <p class="flex items-start gap-1.5 text-[12.5px] text-muted">
      <Hourglass size={13} class="mt-0.5 shrink-0 text-faint" />
      <span>Starts once these pass their checks: <span class="text-text">{substep.waitingOn.join(", ")}</span></span>
    </p>
  {:else if substep.after.length > 0}
    <p class="flex items-start gap-1.5 text-[12.5px] text-faint">
      <CornerDownRight size={13} class="mt-0.5 shrink-0" />
      <span>Builds on {substep.after.join(", ")}</span>
    </p>
  {/if}
</header>
