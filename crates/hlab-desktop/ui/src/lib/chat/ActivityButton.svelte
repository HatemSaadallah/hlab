<script lang="ts">
  // Area: chat. Top-bar summary of working agents, checks and the queue; opens the list.
  // Beside it: the usage-limit and GPU readouts, and the button that shows the chat.
  import { DropdownMenu } from "bits-ui";
  import { Activity, ChevronDown, Cpu, Gauge, MessageSquare } from "@lucide/svelte";
  import { commands, type ActivityRowView } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { clock } from "./clock.svelte";
  import Spinner from "./Spinner.svelte";
  import { elapsedLabel } from "./time";
  import { activityTone } from "./tones";

  const summary = new Live(() => commands.activitySummary());
  const view = $derived(summary.data);
  let open = $state(false);
  let error = $state<string>();

  const plural = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many}`;
  const quiet = $derived(!view || (view.working === 0 && view.needYou === 0 && view.checks === 0 && view.queued === 0));

  async function jump(row: ActivityRowView) {
    const result = await commands.jumpToAgent(row.agent);
    if (result.status === "error") {
      error = result.error;
      return;
    }
    error = undefined;
    // The create pages stand in for the board, inspector and chat; the agent is behind them.
    ui.create = "closed";
    if (result.data !== "card") ui.chatOpen = true;
    if (result.data !== "chat") ui.tab = "playbook";
  }
</script>

<div class="flex items-center gap-2">
  {#if view?.limitReached}
    <span class="flex items-center gap-1.5 rounded-full bg-danger/12 px-2.5 py-1 text-[12px] font-medium text-danger" title="An agent stopped at its usage limit. Open the chat or its substep to continue.">
      <Gauge size={13} /> Usage limit reached
    </span>
  {/if}
  {#if view?.gpu}
    {@const gpu = view.gpu}
    <span class="hidden items-center gap-1.5 text-[12px] text-muted tabular-nums lg:flex" title={gpu.name}>
      <Cpu size={13} class="text-faint" />
      GPU {Math.round(gpu.utilPercent ?? 0)}% · {(gpu.usedGib ?? 0).toFixed(1)}/{(gpu.totalGib ?? 0).toFixed(1)} GiB
    </span>
  {/if}

  <DropdownMenu.Root bind:open>
    <DropdownMenu.Trigger
      class="flex h-7.5 items-center gap-2 rounded-lg px-2 text-[12.5px] transition-colors hover:bg-surface-2 data-[state=open]:bg-surface-2"
      aria-label="What is running"
    >
      {#if quiet}
        <span class="flex items-center gap-1.5 text-muted"><Activity size={14} class="text-faint" /> Nothing running</span>
      {:else if view}
        {#if view.working > 0}
          <span class="flex items-center gap-1.5 rounded-full bg-agent/12 px-2 py-0.5 font-medium text-agent">
            <Spinner tone="agent" size={11} />{plural(view.working, "agent working", "agents working")}
          </span>
        {/if}
        {#if view.needYou > 0}
          <span class="flex items-center gap-1.5 rounded-full bg-warning/12 px-2 py-0.5 font-medium text-warning">
            <StatusDot tone="warning" pulse />{view.needYou} need{view.needYou === 1 ? "s" : ""} you
          </span>
        {/if}
        {#if view.checks > 0}<span class="text-muted">{plural(view.checks, "check running", "checks running")}</span>{/if}
        {#if view.queued > 0}<span class="text-muted">{view.queued} queued</span>{/if}
      {/if}
      <ChevronDown size={13} class="text-faint" />
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content
        align="end"
        sideOffset={6}
        class="z-50 w-[420px] rounded-xl border border-line bg-surface-2 p-1.5 shadow-panel"
      >
        <p class="px-2.5 pt-1.5 pb-1 text-[11.5px] font-semibold tracking-wide text-faint uppercase">Going on now</p>
        {#if !view || view.rows.length === 0}
          <p class="px-2.5 py-3 text-[12.5px] text-muted">Nothing is running. Agents start from a substep's activity or the project chat.</p>
        {:else}
          {#each view.rows as row (row.kind + row.agent)}
            <DropdownMenu.Item
              class="flex cursor-pointer items-start gap-2.5 rounded-lg px-2.5 py-2 outline-none data-[highlighted]:bg-surface-3"
              onSelect={() => jump(row)}
            >
              <span class="mt-1">
                {#if row.kind === "working" || row.kind === "queued"}
                  <Spinner tone={activityTone[row.kind]} size={11} />
                {:else}
                  <StatusDot tone={activityTone[row.kind]} pulse={row.kind === "needs-you"} />
                {/if}
              </span>
              <span class="min-w-0 flex-1">
                <span class="block truncate text-[13px] font-medium" title={row.title}>{row.title}</span>
                <span class="flex gap-1.5 text-[12px] text-muted">
                  <span class="truncate">{row.detail}</span>
                  {#if row.since != null}<span class="shrink-0 tabular-nums text-faint">· {elapsedLabel(clock.now - row.since)}</span>{/if}
                </span>
              </span>
            </DropdownMenu.Item>
          {/each}
        {/if}
        {#if error}<p role="alert" class="px-2.5 py-1.5 text-[12px] text-danger">{error}</p>{/if}
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>

  <button
    type="button"
    class="relative grid size-7 place-items-center rounded-md transition-colors {ui.chatOpen ? 'bg-surface-2 text-text' : 'text-muted hover:bg-surface-2 hover:text-text'}"
    aria-label={ui.chatOpen ? "Hide the project chat" : "Show the project chat"}
    aria-pressed={ui.chatOpen}
    title="Project chat"
    onclick={() => (ui.chatOpen = !ui.chatOpen)}
  >
    <MessageSquare size={15} />
    {#if view?.leadNeedsYou}<span class="absolute top-1 right-1"><StatusDot tone="warning" /></span>{/if}
  </button>
</div>
