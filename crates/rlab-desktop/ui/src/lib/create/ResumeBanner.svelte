<script lang="ts">
  // Area: create. Offers to resume agents that were working when Assay closed. It is
  // always on screen, so it also hosts the area's window-wide parts (CreateHost).
  import { ChevronDown, Play, RotateCcw } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import { commands } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import CreateHost from "./CreateHost.svelte";

  const status = new Live(() => commands.createStatus());
  const pending = $derived(status.data?.interrupted ?? []);
  let expanded = $state(false);
  let busy = $state<string>();
  let error = $state<string>();

  const headline = $derived(
    pending.length === 1 ? `“${pending[0]?.title}” was working when Assay closed.` : `${pending.length} agents were working when Assay closed.`,
  );

  async function resume(cardIds: string[], which: string) {
    busy = which;
    error = await act(() => commands.resumeInterrupted(cardIds));
    busy = undefined;
    void status.refresh();
  }

  async function dismiss() {
    busy = "dismiss";
    error = await act(() => commands.dismissInterrupted());
    busy = undefined;
    void status.refresh();
  }
</script>

<CreateHost {status} />

{#if pending.length > 0}
  <section transition:slide={{ duration: 180 }} aria-label="Interrupted agents" class="border-b border-warning/30 bg-warning/8">
    <div class="flex items-center gap-3 px-4 py-2.5">
      <StatusDot tone="warning" pulse />
      <div class="min-w-0 flex-1">
        <p class="truncate text-[13px] font-medium">{headline}</p>
        <p class="truncate text-[12px] text-muted" title={pending.map((agent) => agent.title).join(" · ")}>
          {#if pending.length === 1}Pick up where it stopped, or dismiss to leave it stopped.{:else}{pending.map((agent) => agent.title).join(" · ")}{/if}
        </p>
      </div>
      {#if pending.length > 1}
        <Button size="sm" variant="ghost" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
          {expanded ? "Hide" : "Choose…"}
          <ChevronDown size={13} class="transition-transform {expanded ? 'rotate-180' : ''}" />
        </Button>
      {/if}
      <Button size="sm" variant="ghost" busy={busy === "dismiss"} disabled={busy !== undefined} onclick={dismiss}>Dismiss</Button>
      <Button size="sm" variant="primary" busy={busy === "all"} disabled={busy !== undefined} onclick={() => resume(pending.map((agent) => agent.cardId), "all")}>
        <RotateCcw size={13} />
        {pending.length === 1 ? "Resume" : "Resume all"}
      </Button>
    </div>
    {#if error}<p role="alert" class="selectable px-4 pb-2.5 pl-9 text-[12.5px] text-danger">{error}</p>{/if}
    {#if expanded && pending.length > 1}
      <ul transition:slide={{ duration: 160 }} class="mx-4 mb-3 ml-9 divide-y divide-line overflow-hidden rounded-lg border border-line bg-surface">
        {#each pending as agent (agent.cardId)}
          <li class="flex items-center gap-3 px-3 py-1.5">
            <span class="min-w-0 flex-1 truncate text-[13px]" title={agent.title}>{agent.title}</span>
            <Button size="sm" variant="secondary" busy={busy === agent.cardId} disabled={busy !== undefined} onclick={() => resume([agent.cardId], agent.cardId)}>
              <Play size={12} />
              Resume
            </Button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}
