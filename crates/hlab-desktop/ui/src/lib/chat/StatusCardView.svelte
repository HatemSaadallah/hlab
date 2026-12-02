<script lang="ts">
  // What an agent or substep is doing: a headline, a live elapsed time while working, one
  // line on what the researcher can do, and the controls that fit the state.
  import {
    AlarmClock,
    Ban,
    Circle,
    CircleAlert,
    CircleCheck,
    Gauge,
    Hand,
    Hourglass,
    MessageCircleQuestion,
    MessageSquare,
    OctagonAlert,
    Pause,
    ShieldCheck,
    Square,
  } from "@lucide/svelte";
  import type { Component, Snippet } from "svelte";
  import type { StatusCard, StatusKind } from "$lib/ipc/bindings";
  import { toneSoft } from "$lib/ui/tone";
  import { clock } from "./clock.svelte";
  import Spinner from "./Spinner.svelte";
  import { elapsedLabel, exactTime, timeLeft } from "./time";
  import { statusTone, toneCard } from "./tones";

  let { status, actions }: { status: StatusCard; actions?: Snippet } = $props();

  const icons: Partial<Record<StatusKind, Component>> = {
    "not-started": Circle,
    "needs-you": MessageCircleQuestion,
    "limit-reached": Gauge,
    snoozed: AlarmClock,
    idle: MessageSquare,
    stopped: Square,
    done: ShieldCheck,
    "done-unchecked": CircleCheck,
    "waiting-for-check": Hourglass,
    blocked: OctagonAlert,
    "needs-decision": Hand,
    abandoned: Ban,
    paused: Pause,
    "stopped-early": CircleAlert,
    "queued-long": Hourglass,
    quiet: CircleAlert,
  };
  const tone = $derived(statusTone[status.kind]);
  const Icon = $derived(icons[status.kind] ?? Circle);
  const working = $derived(status.kind === "working");
</script>

<section class="rounded-xl border p-3.5 transition-colors duration-300 {toneCard[tone]}" aria-label="Status" data-status={status.kind}>
  <div class="flex items-start gap-3">
    <div class="grid size-8 shrink-0 place-items-center rounded-lg {toneSoft[tone]}">
      {#if status.busy}<Spinner {tone} size={15} />{:else}<Icon size={16} />{/if}
    </div>
    <div class="min-w-0 flex-1">
      <div class="flex min-w-0 items-baseline gap-2">
        <h3 class="truncate text-[13.5px] font-semibold" title={status.headline}>{status.headline}</h3>
        {#if status.since != null}
          <span class="shrink-0 text-[12px] text-muted tabular-nums" title={`Started ${exactTime(status.since)}`}>
            {elapsedLabel(clock.now - status.since)}
          </span>
        {/if}
        {#if status.until != null}
          <span class="shrink-0 text-[12px] text-muted tabular-nums" title={exactTime(status.until)}>
            resumes in {timeLeft(status.until, clock.now)}
          </span>
        {/if}
      </div>
      <p class="mt-0.5 text-[12.5px] leading-snug text-muted">{status.hint}</p>
    </div>
    {#if actions}<div class="flex shrink-0 flex-wrap items-center justify-end gap-1.5">{@render actions()}</div>{/if}
  </div>
  {#if working}
    <div class="mt-3 h-0.5 overflow-hidden rounded-full bg-agent/15" role="progressbar" aria-label="Working">
      <div class="bar h-full w-1/3 rounded-full bg-agent/70"></div>
    </div>
  {/if}
</section>

<style>
  .bar {
    animation: slide 1.6s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(300%);
    }
  }
</style>
