<script lang="ts">
  // Before the planner has proposed anything: what its agent is doing (planning, waiting
  // for the researcher or a slot, stopped), with the way forward, and a faint outline of
  // the review that will appear.
  import { CirclePause, Hourglass, MessageCircleQuestionMark, Play, Sparkles } from "@lucide/svelte";
  import type { PlannerStatus } from "$lib/ipc/bindings";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";

  type Props = { planner: PlannerStatus; restarting: boolean; ondiscard: () => void; onrestart: () => void; discardLabel?: string };
  let { planner, restarting, ondiscard, onrestart, discardLabel = "Discard this plan" }: Props = $props();

  const working = $derived(planner.state === "working");

  // Opens the chat if it is hidden, and puts the cursor in its message box either way.
  function replyInChat() {
    ui.chatOpen = true;
    ui.focusChat += 1;
  }
  const Icon = $derived(
    {
      working: Sparkles,
      "waiting-for-you": MessageCircleQuestionMark,
      queued: Hourglass,
      "at-limit": Hourglass,
      stopped: CirclePause,
    }[planner.state],
  );
</script>

<div class="flex flex-1 flex-col items-center px-6 pt-16 text-center" role="region" aria-label="Planner">
  <div class="relative grid size-14 place-items-center">
    {#if working}<span class="absolute inset-0 animate-ping rounded-full bg-agent/20 [animation-duration:2.4s]"></span>{/if}
    <span class="relative grid size-12 place-items-center rounded-full {working ? 'bg-agent/15 text-agent' : planner.state === 'stopped' ? 'bg-surface-3 text-muted' : 'bg-warning/15 text-warning'}">
      <Icon size={22} />
    </span>
  </div>
  <h2 class="mt-5 text-[17px] font-semibold tracking-tight">{planner.headline}</h2>
  <p class="mt-1.5 max-w-md text-[13px] leading-relaxed text-muted">{planner.detail}</p>
  {#if planner.state === "stopped"}
    <div class="mt-5 flex items-center gap-2">
      <Button size="sm" variant="primary" busy={restarting} onclick={onrestart}><Play size={13} />Start the planner again</Button>
      <Button size="sm" variant="ghost" onclick={replyInChat}>Reply in the chat</Button>
    </div>
  {:else if planner.state === "waiting-for-you"}
    <Button class="mt-5" size="sm" variant="primary" onclick={replyInChat}>Reply in the chat</Button>
  {/if}
  {#if working}
    <div class="mt-8 w-full max-w-lg space-y-2 opacity-60" aria-hidden="true">
      {#each [0.9, 0.7, 0.8] as width, index (index)}
        <div class="flex items-center gap-3 rounded-lg border border-dashed border-line px-4 py-3">
          <span class="size-4 rounded border border-line"></span>
          <span class="h-2.5 animate-pulse rounded-full bg-surface-3" style:width="{width * 70}%" style:animation-delay="{index * 180}ms"></span>
        </div>
      {/each}
    </div>
  {/if}
  <Button class="mt-8" size="sm" variant="ghost" onclick={ondiscard}>{discardLabel}</Button>
</div>
