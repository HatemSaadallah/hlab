<script lang="ts">
  // One major step of the proposal and its substeps; each can be selected for a note.
  import { Check, CircleHelp, GitMerge, Package, ShieldCheck, Timer, Zap } from "@lucide/svelte";
  import type { PlannedMajorStep } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import { toneSoft } from "$lib/ui/tone";
  import { counted, majorTone, stepKey, type StepKey } from "./review";

  type Props = { major: PlannedMajorStep; index: number; selected: StepKey[]; ontoggle: (key: StepKey) => void };
  let { major, index, selected, ontoggle }: Props = $props();

  const majorKey = $derived(stepKey("major", major.id));
</script>

{#snippet tick(chosen: boolean)}
  <span class="mt-0.5 grid size-4 shrink-0 place-items-center rounded border transition-colors {chosen ? 'border-warning bg-warning text-bg' : 'border-line-strong'}">
    {#if chosen}<Check size={11} strokeWidth={3} />{/if}
  </span>
{/snippet}

<section class="overflow-hidden rounded-panel border border-line bg-surface">
  <button
    type="button"
    role="checkbox"
    aria-checked={selected.includes(majorKey)}
    aria-label={`${major.title} (whole step)`}
    class="flex w-full items-start gap-3 px-4 py-3.5 text-left transition-colors hover:bg-surface-2 {selected.includes(majorKey) ? 'bg-warning/10' : ''}"
    onclick={() => ontoggle(majorKey)}
  >
    {@render tick(selected.includes(majorKey))}
    <span class="grid size-6 shrink-0 place-items-center rounded-md text-[12px] font-semibold tabular-nums {toneSoft[majorTone(index)]}">{index + 1}</span>
    <span class="min-w-0 flex-1">
      <span class="block text-[14px] font-semibold">{major.title}</span>
      {#if major.summary}<span class="mt-0.5 block text-[12.5px] leading-relaxed text-muted">{major.summary}</span>{/if}
    </span>
    <span class="shrink-0 pt-0.5 text-[12px] text-faint tabular-nums">{counted(major.substeps.length, "substep")}</span>
  </button>

  <ul>
    {#each major.substeps as substep (substep.id)}
      {@const key = stepKey("substep", substep.id)}
      {@const chosen = selected.includes(key)}
      <li class="border-t border-line">
        <button
          type="button"
          role="checkbox"
          aria-checked={chosen}
          aria-label={substep.title}
          class="flex w-full items-start gap-3 py-3 pr-4 pl-4 text-left transition-colors hover:bg-surface-2 {chosen ? 'bg-warning/10' : ''}"
          onclick={() => ontoggle(key)}
        >
          {@render tick(chosen)}
          <span class="w-6 shrink-0"></span>
          <span class="flex min-w-0 flex-1 flex-col gap-1">
            <span class="flex flex-wrap items-center gap-2">
              <span class="text-[13.5px] font-medium">{substep.title}</span>
              <Badge tone={substep.kind === "Asks you" ? "warning" : substep.kind === "Run" ? "info" : "neutral"}>{substep.kind}</Badge>
              {#if substep.estimate}<span class="flex items-center gap-1 text-[12px] text-faint tabular-nums"><Timer size={12} />{substep.estimate}</span>{/if}
            </span>
            {#if substep.summary}<span class="text-[12.5px] leading-relaxed text-muted">{substep.summary}</span>{/if}
            <span class="mt-0.5 flex flex-col gap-1 text-[12px] text-faint">
              <span class="flex items-center gap-1.5">
                {#if substep.dependsOn.length === 0}<Zap size={12} class="text-accent" />{:else}<GitMerge size={12} />{/if}
                {substep.starts}
              </span>
              {#if substep.produces.length > 0}
                <span class="flex flex-wrap items-center gap-1.5">
                  <Package size={12} />Produces
                  {#each substep.produces as output (output)}<code class="rounded bg-surface-2 px-1.5 py-px font-mono text-[11.5px] text-muted">{output}</code>{/each}
                </span>
              {/if}
              {#if substep.gate}<span class="flex items-center gap-1.5"><ShieldCheck size={12} />{substep.gate}</span>{/if}
              {#each substep.asks as question, index (index)}
                <span class="flex items-start gap-1.5"><CircleHelp size={12} class="mt-0.5 shrink-0 text-warning" />Will ask you: {question}</span>
              {/each}
            </span>
          </span>
        </button>
      </li>
    {/each}
  </ul>
</section>
