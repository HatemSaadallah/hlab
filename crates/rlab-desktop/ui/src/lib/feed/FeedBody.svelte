<script lang="ts">
  // One substep's activity: status card and controls, check controls, the reopen box, its
  // recent conversation, what its agent waits on, and a note box.
  import { ChevronDown, Clock, MessagesSquare } from "@lucide/svelte";
  import { commands, type AgentAction } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import Composer from "$lib/chat/Composer.svelte";
  import AgentModelChip from "$lib/status/AgentModelChip.svelte";
  import { outcomeOf } from "$lib/chat/composer";
  import Conversation from "$lib/chat/Conversation.svelte";
  import LimitBanner from "$lib/chat/LimitBanner.svelte";
  import RequestForm from "$lib/chat/RequestForm.svelte";
  import StatusCardView from "$lib/chat/StatusCardView.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import CheckControls from "./CheckControls.svelte";
  import { feedPanel } from "./feedPanel.svelte";
  import ReopenBox from "./ReopenBox.svelte";
  import RunsOn from "./RunsOn.svelte";

  let { cardId }: { cardId: string } = $props();

  let showAll = $state(false);
  let reopening = $state(false);
  let busy = $state<string>();
  let error = $state<string>();
  const feed = new Live(() => commands.substepFeed(cardId, showAll));
  const view = $derived(feed.data);

  const toggleLabel = { cancel: "Cancel", stop: "Stop", start: "Start" } as const;

  async function run(key: string, action: AgentAction) {
    busy = key;
    error = await act(() => commands.agentAction(cardId, action));
    busy = undefined;
  }

  function showEarlier() {
    showAll = true;
    void feed.refresh();
  }

  const send = (text: string, attachments: string[]) =>
    outcomeOf(() => commands.sendToSubstep(cardId, text, attachments));
</script>

<section class="rounded-panel border border-line bg-surface shadow-panel" aria-label="Substep activity">
  <header class="flex flex-wrap items-center gap-3 px-4 py-3 {feedPanel.folded ? '' : 'border-b border-line'}">
    <button
      type="button"
      class="flex items-center gap-1.5 text-[13px] font-semibold"
      aria-expanded={!feedPanel.folded}
      onclick={() => (feedPanel.folded = !feedPanel.folded)}
    >
      <ChevronDown size={14} class="text-faint transition-transform {feedPanel.folded ? '-rotate-90' : ''}" />
      Activity
    </button>
    <div class="flex-1"></div>
    {#if view}<RunsOn {cardId} runsOn={view.runsOn} />{/if}
  </header>

  {#if !feedPanel.folded}
    <div class="space-y-3 p-4">
      {#if feed.loading}
        <Skeleton class="h-[74px] w-full" />
        <Skeleton class="h-4 w-3/4" />
        <Skeleton class="h-4 w-1/2" />
      {:else if !view}
        <p class="text-[12.5px] text-danger">{feed.error ?? "Its activity could not be loaded."}</p>
      {:else}
        <StatusCardView status={view.status}>
          {#snippet actions()}
            {#if view.canContinue}
              <Button size="sm" variant="primary" busy={busy === "continue"} onclick={() => run("continue", { kind: "continue" })}>Continue</Button>
            {/if}
            {#if view.canInterrupt}
              <Button size="sm" variant="ghost" busy={busy === "interrupt"} onclick={() => run("interrupt", { kind: "interrupt" })}>Interrupt</Button>
            {/if}
            {#if view.toggle}
              {@const toggle = view.toggle}
              <Button
                size="sm"
                variant={toggle === "start" ? "secondary" : "ghost"}
                busy={busy === toggle}
                onclick={() => run(toggle, { kind: toggle === "start" ? "start" : "stop" })}
              >
                {toggleLabel[toggle]}
              </Button>
            {/if}
            {#if view.canReopen}
              <Button size="sm" variant={reopening ? "secondary" : "ghost"} aria-expanded={reopening} onclick={() => (reopening = !reopening)}>
                Reopen with notes…
              </Button>
            {/if}
          {/snippet}
        </StatusCardView>
        {#if error}<p role="alert" class="text-[12px] text-danger">{error}</p>{/if}
        {#if view.limit}<LimitBanner {cardId} limit={view.limit} />{/if}
        {#if view.check}<CheckControls {cardId} check={view.check} />{/if}
        {#if reopening && view.canReopen}<ReopenBox {cardId} onclose={() => (reopening = false)} />{/if}

        {#if view.earlier > 0}
          <button type="button" class="w-full rounded-lg py-1.5 text-[12px] text-muted hover:bg-surface-2 hover:text-text" onclick={showEarlier}>
            Show {view.earlier} earlier {view.earlier === 1 ? "item" : "items"}
          </button>
        {/if}
        {#if view.historyError}<p role="alert" class="text-[12px] text-danger">{view.historyError}</p>{/if}
        {#if view.entries.length > 0}
          <div class="pt-1"><Conversation entries={view.entries} offset={view.earlier} /></div>
        {:else if !view.waitingFirstPrompt && !view.pending && !view.historyError}
          <EmptyState icon={MessagesSquare} title="No activity yet" detail={view.emptyHint} />
        {/if}

        {#if view.waitingFirstPrompt}
          <p class="flex items-center gap-2 rounded-lg bg-surface-2 px-3 py-2 text-[12.5px] text-muted">
            <Clock size={13} class="shrink-0" />
            <span class="min-w-0 truncate" title={view.waitingFirstPrompt}>Sends when its agent starts: “{view.waitingFirstPrompt}”</span>
          </p>
        {/if}
        {#if view.pending}
          <RequestForm {cardId} request={view.pending} more={view.morePending} />
        {:else if !reopening}
          <Composer
            placeholder="Ask this agent something, or tell it what to do"
            hint={view.composerHint}
            onsubmit={send}
            label="Note to this substep's agent"
            history={view.entries.filter((entry) => entry.kind === "user").map((entry) => entry.text)}
          >
            {#snippet actions()}<AgentModelChip role="work" />{/snippet}
          </Composer>
        {/if}
      {/if}
    </div>
  {/if}
</section>
