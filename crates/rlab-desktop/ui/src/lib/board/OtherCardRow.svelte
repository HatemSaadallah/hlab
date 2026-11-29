<script lang="ts">
  // A planner or an earlier task, below the workflow.
  import { ClipboardList, History } from "@lucide/svelte";
  import type { AgentMarker, BoardCard } from "$lib/ipc/bindings";
  import Spinner from "$lib/ui/Spinner.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import type { Tone } from "$lib/ui/tone";

  type Props = { card: BoardCard; selected: boolean; onselect: (cardId: string) => void };
  let { card, selected, onselect }: Props = $props();

  const markers: Record<AgentMarker, { tone: Tone; label: string } | null> = {
    none: null,
    working: { tone: "agent", label: "Working" },
    queued: { tone: "neutral", label: "Waiting for a free session" },
    "needs-you": { tone: "warning", label: "Needs your answer" },
    "limit-reached": { tone: "danger", label: "Usage limit reached" },
    idle: { tone: "success", label: "Waiting for your message" },
  };
  const marker = $derived(markers[card.agent]);
  const planning = $derived(card.role === "planning" || card.role === "revising");
  const roleLabel = $derived({ planning: "Planning", revising: "Changing the workflow", "taken-out": "Taken out by a revision", "prior-task": "Prior task" }[card.role]);
</script>

<button
  type="button"
  data-card={card.cardId}
  aria-current={selected ? "true" : undefined}
  class="relative flex w-full items-start gap-2.5 rounded-lg py-2 pr-2.5 pl-3 text-left transition-colors duration-150 {selected
    ? 'bg-surface-3'
    : 'hover:bg-surface-2'}"
  onclick={() => onselect(card.cardId)}
>
  {#if selected}<span class="absolute inset-y-2 left-0 w-0.5 rounded-full bg-accent"></span>{/if}
  <span class="mt-[3px] shrink-0 {planning ? 'text-agent' : 'text-faint'}">
    {#if planning}<ClipboardList size={14} />{:else}<History size={14} />{/if}
  </span>
  <span class="min-w-0 flex-1">
    <span class="block truncate text-[13px] font-medium" title={card.title}>{card.title}</span>
    <span class="mt-0.5 flex min-w-0 items-center gap-1.5 text-[11.5px] text-muted">
      <span class="shrink-0">{roleLabel}</span>
      {#if marker}
        <span class="text-faint">·</span>
        {#if card.agent === "working" || card.agent === "queued"}
          <Spinner size={9} class="text-agent" />
        {:else}
          <StatusDot tone={marker.tone} />
        {/if}
        <span class="truncate" title={card.activity ?? marker.label}>{card.activity ?? marker.label}</span>
      {/if}
    </span>
  </span>
</button>
