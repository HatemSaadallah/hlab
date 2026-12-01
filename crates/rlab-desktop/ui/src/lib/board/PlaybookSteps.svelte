<script lang="ts">
  // The card's playbook steps in order. Opening a step shows its recorded events.
  import { ChevronDown } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import StepEvents from "$lib/history/StepEvents.svelte";
  import { commands, type PlaybookStep } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import { stepState } from "$lib/status";
  import Badge from "$lib/ui/Badge.svelte";
  import { stepKind } from "./substep";

  type Props = { cardId: string; steps: PlaybookStep[]; openStep: string | null };
  let { cardId, steps, openStep }: Props = $props();

  let error = $state<string>();
  const done = $derived(steps.filter((step) => step.state === "done").length);

  async function toggle(stepId: string) {
    error = await act(() => commands.toggleStep(stepId));
  }
</script>

<section aria-labelledby="playbook-steps">
  <div class="mb-2 flex items-baseline gap-2">
    <h3 id="playbook-steps" class="text-[13px] font-semibold">Playbook steps</h3>
    <span class="text-[12px] text-faint tabular-nums">{done} of {steps.length} done</span>
  </div>
  {#if error}<p class="selectable mb-2 text-[12px] text-danger" role="alert">{error}</p>{/if}
  {#if steps.length === 0}
    <p class="rounded-panel border border-dashed border-line px-4 py-3 text-[12.5px] text-muted">This card's playbook has no steps.</p>
  {:else}
    <ol class="divide-y divide-line overflow-hidden rounded-panel border border-line bg-surface shadow-panel">
      {#each steps as step, index (step.stepId)}
        {@const open = openStep === step.stepId}
        {@const kind = stepKind[step.kind]}
        {@const tone = stepState[step.state].tone}
        <li>
          <button
            type="button"
            class="flex w-full items-center gap-3 px-4 py-2.5 text-left transition-colors hover:bg-surface-2 {open ? 'bg-surface-2' : ''}"
            aria-expanded={open}
            onclick={() => toggle(step.stepId)}
          >
            <span class="grid size-6 shrink-0 place-items-center rounded-full border text-[11px] font-semibold tabular-nums {step.state === 'done'
              ? 'border-success/40 bg-success/15 text-success'
              : step.state === 'active'
                ? 'border-agent/50 bg-agent/15 text-agent'
                : 'border-line text-muted'}">{index + 1}</span>
            <span class="min-w-0 flex-1">
              <span class="block truncate text-[13px] font-medium" title={step.title}>{step.title}</span>
              <span class="flex items-center gap-1 text-[11.5px] text-faint"><kind.icon size={11} />{kind.label}</span>
            </span>
            <Badge {tone}>{step.stateLabel}</Badge>
            {#if step.tokens}
              <span
                class="shrink-0 text-right text-[11.5px] text-muted tabular-nums"
                title="{step.tokens.label} tokens ({step.tokens.detail})"
              >
                {step.tokens.label} tok
              </span>
            {/if}
            <span class="w-16 shrink-0 text-right text-[12px] text-faint tabular-nums">
              {step.eventCount === 0 ? "No events" : step.eventCount === 1 ? "1 event" : `${step.eventCount} events`}
            </span>
            <ChevronDown size={14} class="shrink-0 text-faint transition-transform duration-200 {open ? 'rotate-180' : ''}" />
          </button>
          {#if open}
            <div class="border-t border-line bg-bg/40 px-4 py-3" transition:slide={{ duration: 160 }}>
              <StepEvents {cardId} stepId={step.stepId} />
            </div>
          {/if}
        </li>
      {/each}
    </ol>
  {/if}
</section>
