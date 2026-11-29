<script lang="ts">
  // One major step of a proposed change: each substep marked with what the change does
  // to it, the planner's reason and where it stands now. Any substep can be selected
  // for a note, including one the change takes out ("keep this one").
  import { ArrowRight, Check, GitBranch } from "@lucide/svelte";
  import type { RevisedMajorStep } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import { toneSoft } from "$lib/ui/tone";
  import { majorTone, stepKey, type StepKey } from "./review";
  import { changeTone, takenOut } from "./revision";

  type Props = { step: RevisedMajorStep; index: number; selected: StepKey[]; ontoggle: (key: StepKey) => void };
  let { step, index, selected, ontoggle }: Props = $props();

  const removedGroup = $derived(step.id === "taken-out");
</script>

<section class="overflow-hidden rounded-panel border border-line bg-surface" aria-label={step.title}>
  <header class="flex items-center gap-3 border-b border-line px-4 py-3">
    {#if removedGroup}
      <span class="grid size-6 shrink-0 place-items-center rounded-md bg-danger/15 text-[12px] font-semibold text-danger">–</span>
    {:else}
      <span class="grid size-6 shrink-0 place-items-center rounded-md text-[12px] font-semibold tabular-nums {toneSoft[majorTone(index)]}">{index + 1}</span>
    {/if}
    <h3 class="min-w-0 flex-1 truncate text-[14px] font-semibold" title={step.title}>{step.title}</h3>
  </header>
  <ul>
    {#each step.substeps as substep (substep.id)}
      {@const key = stepKey("substep", substep.id)}
      {@const chosen = selected.includes(key)}
      {@const out = takenOut(substep.change)}
      {@const quiet = substep.change === "unchanged"}
      <li class="border-t border-line first:border-t-0" data-change={substep.change}>
        {#snippet row()}
          <span class="mt-0.5 grid size-4 shrink-0 place-items-center rounded border {chosen ? 'border-warning bg-warning text-bg' : 'border-line-strong'}">
            {#if chosen}<Check size={11} strokeWidth={3} />{/if}
          </span>
          <span class="flex min-w-0 flex-1 flex-col gap-1 {quiet ? 'opacity-70' : ''}">
            <span class="flex flex-wrap items-center gap-2">
              <Badge tone={changeTone[substep.change]}>{substep.changeLabel}</Badge>
              <span class="text-[13.5px] font-medium {out ? 'text-muted line-through decoration-danger/50' : ''}">{substep.title}</span>
              {#if substep.now}<span class="text-[12px] text-faint">Now: {substep.now}</span>{/if}
            </span>
            {#if substep.reason}<span class="selectable text-[12.5px] leading-relaxed text-muted">{substep.reason}</span>{/if}
            {#if substep.rewired}
              <span class="flex items-start gap-1.5 text-[12px] leading-relaxed {substep.rewired.warning ? 'text-warning' : 'text-faint'}">
                <GitBranch size={12} class="mt-0.5 shrink-0" />{substep.rewired.text}
              </span>
            {/if}
            {#if substep.replacedBy.length > 0}
              <span class="flex flex-wrap items-center gap-1.5 text-[12px] text-faint">
                <ArrowRight size={12} />Replaced by
                {#each substep.replacedBy as title (title)}<span class="rounded bg-success/10 px-1.5 py-px text-success">{title}</span>{/each}
              </span>
            {/if}
          </span>
        {/snippet}
        <button
          type="button"
          role="checkbox"
          aria-checked={chosen}
          aria-label={substep.title}
          class="flex w-full items-start gap-3 px-4 py-3 text-left transition-colors hover:bg-surface-2 {chosen ? 'bg-warning/10' : out ? 'bg-danger/[0.03]' : ''}"
          onclick={() => ontoggle(key)}
        >
          {@render row()}
        </button>
      </li>
    {/each}
  </ul>
</section>
