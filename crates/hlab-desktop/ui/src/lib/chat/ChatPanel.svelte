<script lang="ts">
  // The right column: the project chat with the lead, or the planner while one is
  // selected. Its session settings, the usage-limit banner, the conversation, and a
  // composer (or the request the agent waits on).
  import { ArrowDown, Bot, PanelRightClose, Sparkles } from "@lucide/svelte";
  import { tick } from "svelte";
  import { commands, type AgentAction } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import ChoiceSelect from "./ChoiceSelect.svelte";
  import AgentModelChip from "$lib/status/AgentModelChip.svelte";
  import Composer from "./Composer.svelte";
  import { outcomeOf } from "./composer";
  import Conversation from "./Conversation.svelte";
  import LimitBanner from "./LimitBanner.svelte";
  import RequestForm from "./RequestForm.svelte";
  import StatusCardView from "./StatusCardView.svelte";
  import UsageMeters from "./UsageMeters.svelte";

  const panel = new Live(() => commands.chatPanel());
  const view = $derived(panel.data);

  let scroller: HTMLDivElement | undefined = $state();
  let composer: Composer | undefined = $state();
  let atBottom = $state(true);
  let unseen = $state(false);
  let error = $state<string>();
  let seen: { target?: string; length: number } = { length: 0 };

  function scrollToBottom(smooth = false) {
    scroller?.scrollTo({ top: scroller.scrollHeight, behavior: smooth ? "smooth" : "auto" });
    unseen = false;
  }

  function onscroll() {
    if (!scroller) return;
    atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 24;
    if (atBottom) unseen = false;
  }

  // Follow new messages while the researcher reads the newest ones; jump to the end when
  // the conversation changes (and drop the draft meant for the other one).
  $effect(() => {
    const target = view?.target;
    const length = (view?.entries.length ?? 0) + (view?.pending ? 1 : 0);
    if (target === undefined) return;
    const switched = target !== seen.target;
    const grew = length !== seen.length;
    seen = { target, length };
    if (switched) composer?.clear();
    if (!switched && !grew) return;
    void tick().then(() => {
      if (switched || atBottom) scrollToBottom();
      else unseen = true;
    });
  });

  async function run(action: AgentAction) {
    if (!view) return;
    const target = view.target;
    error = await act(() => commands.agentAction(target, action));
  }

  async function submit(text: string, attachments: string[]) {
    const target = view?.target;
    if (!target) return "kept" as const;
    return outcomeOf(() => commands.submitChat(target, text, attachments));
  }
</script>

<div class="flex h-full min-h-0 flex-col">
  <header class="flex items-start gap-2.5 border-b border-line px-4 py-3">
    <div class="mt-0.5 grid size-7 shrink-0 place-items-center rounded-lg bg-agent/15 text-agent">
      {#if view?.planning}<Sparkles size={15} />{:else}<Bot size={15} />{/if}
    </div>
    <div class="min-w-0 flex-1">
      <h2 class="text-[13.5px] font-semibold">{view?.title ?? "Project chat"}</h2>
      {#if view?.subtitle}<p class="text-[12px] leading-snug text-muted">{view.subtitle}</p>{/if}
    </div>
    <button
      type="button"
      class="grid size-7 shrink-0 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text"
      aria-label="Hide the chat"
      title="Hide the chat"
      onclick={() => (ui.chatOpen = false)}
    >
      <PanelRightClose size={15} />
    </button>
  </header>

  {#if panel.loading}
    <div class="space-y-3 p-4">
      <Skeleton class="h-16 w-full" />
      <Skeleton class="h-4 w-2/3" />
      <Skeleton class="h-4 w-1/2" />
    </div>
  {:else if !view}
    <p class="p-4 text-[12.5px] text-danger">{panel.error ?? "The chat could not be loaded."}</p>
  {:else}
    <div class="space-y-2.5 border-b border-line px-4 py-3">
      <StatusCardView status={view.status} />
      {#if view.usage}<UsageMeters usage={view.usage} />{/if}
      {#if view.models.length > 0 || view.efforts.length > 0}
        <div class="flex flex-wrap items-center gap-2">
          {#if view.models.length > 0}
            <ChoiceSelect label="Model" choices={view.models} onchoose={(model) => run({ kind: "switch-model", model })} />
          {/if}
          {#if view.efforts.length > 0}
            <ChoiceSelect label="Effort" choices={view.efforts} onchoose={(effort) => run({ kind: "switch-effort", effort })} />
          {/if}
        </div>
      {/if}
      {#if view.limit}<LimitBanner cardId={view.target} limit={view.limit} />{/if}
      {#if error}<p role="alert" class="text-[12px] text-danger">{error}</p>{/if}
    </div>

    <div class="relative min-h-0 flex-1">
      <div bind:this={scroller} {onscroll} class="h-full overflow-y-auto px-4 py-4">
        {#if view.historyError}
          <p role="alert" class="text-[12px] text-danger">{view.historyError}</p>
        {:else if view.entries.length === 0}
          <EmptyState
            icon={view.planning ? Sparkles : Bot}
            title={view.planning ? "No planning yet" : "Ask the lead anything"}
            detail={view.planning
              ? "Describe what the workflow should achieve, then start planning."
              : "It knows every card, run and decision in this project, and can change them for you."}
          />
        {:else}
          <Conversation entries={view.entries} />
        {/if}
      </div>
      {#if unseen}
        <button
          type="button"
          class="absolute bottom-3 left-1/2 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-line bg-surface-3 px-3 py-1 text-[12px] shadow-panel hover:border-line-strong"
          onclick={() => scrollToBottom(true)}
        >
          <ArrowDown size={13} /> New messages
        </button>
      {/if}
    </div>

    <div class="border-t border-line p-3">
      {#if view.pending}
        <RequestForm cardId={view.target} request={view.pending} more={view.morePending} />
      {:else if !view.composer}
        <div class="flex items-center gap-3 rounded-xl border border-line bg-surface-2 px-3 py-2.5">
          <p class="min-w-0 flex-1 text-[12.5px] text-muted">Queued. It starts when a session slot frees up.</p>
          <Button size="sm" variant="ghost" onclick={() => run({ kind: "stop" })}>Cancel</Button>
        </div>
      {:else}
        {@const controls = view.composer}
        <Composer
          bind:this={composer}
          placeholder="Message, paste a link, or attach files"
          submitLabel={controls.sendLabel}
          allowEmpty={!controls.running}
          onsubmit={submit}
          label={view.target === "lead" ? "Message the lead" : "Message the planner"}
          focusOn={ui.focusChat}
          history={view.entries.filter((entry) => entry.kind === "user").map((entry) => entry.text)}
        >
          {#snippet actions()}
            {#if view.target === "lead"}<AgentModelChip role="lead" />{/if}
            {#if controls.canInterrupt}
              <Button size="sm" variant="ghost" onclick={() => run({ kind: "interrupt" })}>Interrupt</Button>
            {/if}
            {#if controls.running}
              <Button size="sm" variant="ghost" onclick={() => run({ kind: "stop" })}>Stop</Button>
            {/if}
          {/snippet}
        </Composer>
      {/if}
    </div>
  {/if}
</div>
