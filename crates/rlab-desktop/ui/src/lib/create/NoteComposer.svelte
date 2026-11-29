<script lang="ts">
  // The sticky note over the bottom of the plan review while steps are selected: one
  // note for every selected step, sent to the planner as one message.
  import { Send, StickyNote, X } from "@lucide/svelte";
  import { fly } from "svelte/transition";
  import { commands, type ProposedPlan } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Keys from "./Keys.svelte";
  import { chips, noteHeading, toSelectedSteps, type StepKey } from "./review";
  import { toast } from "./state.svelte";

  type Props = {
    plannerId: string;
    plan: ProposedPlan;
    plannerRunning: boolean;
    selected: StepKey[];
    /** The note's text, owned by the review so it outlives the composer. */
    note: string;
    ontoggle: (key: StepKey) => void;
    onclear: () => void;
  };
  let { plannerId, plan, plannerRunning, selected, note = $bindable(), ontoggle, onclear }: Props = $props();

  let busy = $state(false);
  let error = $state<string>();
  let textarea = $state<HTMLTextAreaElement>();
  const shown = $derived(chips(plan, selected));

  // Opening the note moves the keyboard to it; later selections leave focus alone.
  $effect(() => textarea?.focus());

  async function send() {
    if (busy) return;
    busy = true;
    error = await act(() => commands.sendPlanNote(plannerId, toSelectedSteps(selected), note));
    busy = false;
    if (error) return;
    note = "";
    onclear();
    toast("Sent to the planner. The revised plan appears here when it is ready.");
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void send();
    } else if (event.key === "Escape") {
      event.preventDefault();
      onclear();
    }
  }
</script>

<div transition:fly={{ y: 24, duration: 180 }} class="pointer-events-auto mx-4 mb-4 rounded-panel border border-warning/45 bg-surface shadow-[0_18px_48px_-16px_rgb(0_0_0/0.55)]">
  <div class="rounded-t-panel bg-warning/8 px-4 pt-3 pb-2.5">
    <div class="flex items-center gap-2">
      <StickyNote size={15} class="text-warning" />
      <h3 class="text-[13px] font-semibold">{noteHeading(shown.length)}</h3>
      <span class="ml-auto text-[12px] text-muted">{plannerRunning ? "The planner gets it right away." : "The planner starts again with your note."}</span>
    </div>
    <ul class="mt-2 flex flex-wrap gap-1.5" aria-label="Selected steps">
      {#each shown as chip (chip.key)}
        <li class="flex h-6 max-w-[260px] items-center gap-1 rounded-full border border-warning/35 bg-warning/12 pr-0.5 pl-2.5 text-[12px]">
          <span class="truncate" title={chip.label}>{chip.label}</span>
          <button type="button" class="grid size-5 shrink-0 place-items-center rounded-full hover:bg-warning/20" aria-label={`Remove ${chip.label}`} onclick={() => ontoggle(chip.key)}>
            <X size={11} />
          </button>
        </li>
      {/each}
    </ul>
  </div>
  <div class="px-4 pt-3 pb-3">
    <textarea
      bind:this={textarea}
      bind:value={note}
      {onkeydown}
      rows="3"
      aria-label="Your suggestion for the selected steps"
      placeholder="Your suggestion for the selected steps"
      class="block w-full resize-none rounded-lg border border-line bg-surface-2 px-3 py-2 text-[13.5px] leading-relaxed outline-none placeholder:text-faint focus:border-warning/70 focus:ring-2 focus:ring-warning/20 focus-visible:outline-none!"
    ></textarea>
    {#if error}<p role="alert" class="selectable mt-2 text-[12.5px] text-danger">{error}</p>{/if}
    <div class="mt-2.5 flex items-center gap-2">
      <span class="text-[12px] text-faint">Esc clears the selection; the note stays</span>
      <span class="flex-1"></span>
      <Button size="sm" variant="ghost" onclick={onclear}>Clear selection</Button>
      <Keys keys={["Ctrl", "Enter"]} />
      <Button size="sm" variant="primary" {busy} disabled={note.trim() === ""} onclick={send}><Send size={13} />Send to planner</Button>
    </div>
  </div>
</div>
