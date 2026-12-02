<script lang="ts">
  // One conversation entry, drawn the same in a substep's feed and in the project chat.
  import { Check, ChevronRight, CircleAlert, Dot, Info, MessageCircleQuestion, X } from "@lucide/svelte";
  import type { ChatEntry } from "$lib/ipc/bindings";
  import Markdown from "./Markdown.svelte";
  import Spinner from "./Spinner.svelte";

  let { entry }: { entry: ChatEntry } = $props();
  let expanded = $state(false);
  const expandable = $derived(
    entry.kind === "tool" && Boolean(entry.output || entry.input || (entry.detail && entry.detail !== entry.description)),
  );
</script>

{#if entry.kind === "user"}
  <div class="flex justify-end">
    <div class="max-w-[88%] rounded-2xl rounded-br-md bg-accent/12 px-3.5 py-2 text-[13px] ring-1 ring-accent/20" data-entry="user">
      <Markdown text={entry.text} />
    </div>
  </div>
{:else if entry.kind === "agent"}
  <div class="text-[13.25px]" data-entry="agent"><Markdown text={entry.text} /></div>
{:else if entry.kind === "question"}
  <div class="rounded-xl border border-warning/30 bg-warning/[0.06] px-3.5 py-2.5" data-entry="question">
    <p class="flex items-center gap-1.5 text-[11.5px] font-medium text-warning">
      <MessageCircleQuestion size={13} /> Question
    </p>
    <p class="selectable mt-1 text-[13px]">{entry.text}</p>
    {#if entry.answer}
      <p class="selectable mt-1.5 text-[13px]"><span class="text-muted">You answered:</span> <span class="font-medium">{entry.answer}</span></p>
    {/if}
  </div>
{:else if entry.kind === "notice"}
  <p
    class="selectable flex items-start gap-1.5 text-[12px] {entry.error ? 'text-danger' : 'text-faint'}"
    data-entry="notice"
  >
    {#if entry.error}<CircleAlert size={13} class="mt-0.5 shrink-0" />{:else}<Info size={13} class="mt-0.5 shrink-0" />{/if}
    <span>{entry.text}</span>
  </p>
{:else}
  <div class="min-w-0" data-entry="tool">
    {#if expandable}
      <button
        type="button"
        class="group -mx-1.5 flex w-[calc(100%+0.75rem)] min-w-0 items-center gap-2 rounded-md px-1.5 py-0.5 text-left text-[12px] text-muted transition-colors hover:bg-surface-2 hover:text-text"
        aria-expanded={expanded}
        onclick={() => (expanded = !expanded)}
      >
        <span class="grid size-4 shrink-0 place-items-center">
          {#if entry.state === "running"}
            <Spinner tone="agent" size={11} />
          {:else if entry.state === "failed"}
            <X size={13} class="text-danger" aria-label="Failed" />
          {:else if entry.state === "recorded"}
            <Dot size={15} class="text-faint" aria-label="Earlier, outcome not recorded" />
          {:else}
            <Check size={13} class="text-success" aria-label="Done" />
          {/if}
        </span>
        <span class="shrink-0 {entry.state === 'running' ? 'text-text' : ''}">{entry.description}</span>
        {#if entry.detail && entry.detail !== entry.description}
          <span class="min-w-0 flex-1 truncate font-mono text-[11.5px] text-faint">{entry.detail}</span>
        {:else}
          <span class="flex-1"></span>
        {/if}
        {#if entry.nested}
          <span class="shrink-0 rounded bg-surface-3 px-1.5 text-[10.5px] text-faint">subagent</span>
        {/if}
        <ChevronRight
          size={12}
          class="shrink-0 text-faint transition-transform duration-150 group-hover:text-muted {expanded ? 'rotate-90' : ''}"
        />
      </button>
      {#if expanded}
        <div class="mt-1.5 ml-6 space-y-2 pb-1">
          {#if entry.output}
            <div
              class="rounded-lg border px-2.5 py-2 {entry.state === 'failed'
                ? 'border-danger/30 bg-danger/[0.06] text-danger'
                : 'border-line bg-surface-2 text-text'}"
            >
              <p class="text-[10.5px] font-semibold tracking-wider uppercase {entry.state === 'failed' ? 'text-danger' : 'text-faint'}">
                {entry.state === "failed" ? "Error / rejection" : "Output"}
              </p>
              <pre class="selectable mt-1 max-h-72 overflow-auto font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap break-words">{entry.output}</pre>
            </div>
          {/if}
          {#if entry.input || (entry.detail && entry.detail !== entry.description)}
            <div class="rounded-lg border border-line bg-surface-2 px-2.5 py-2 text-muted">
              <p class="text-[10.5px] font-semibold tracking-wider text-faint uppercase">Input</p>
              <pre class="selectable mt-1 max-h-56 overflow-auto font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap break-words">{entry.input ?? entry.detail}</pre>
            </div>
          {/if}
          {#if !entry.output && entry.state === "failed"}
            <p class="text-[11.5px] text-faint">No error output was recorded for this call.</p>
          {/if}
        </div>
      {/if}
    {:else}
      <div class="group flex min-w-0 items-center gap-2 text-[12px] text-muted">
        <span class="grid size-4 shrink-0 place-items-center">
          {#if entry.state === "running"}
            <Spinner tone="agent" size={11} />
          {:else if entry.state === "failed"}
            <X size={13} class="text-danger" aria-label="Failed" />
          {:else if entry.state === "recorded"}
            <!-- Restored from the trace, which keeps no outcome. -->
            <Dot size={15} class="text-faint" aria-label="Earlier, outcome not recorded" />
          {:else}
            <Check size={13} class="text-success" aria-label="Done" />
          {/if}
        </span>
        <span class="shrink-0 {entry.state === 'running' ? 'text-text' : ''}">{entry.description}</span>
        {#if entry.nested}
          <span class="ml-auto shrink-0 rounded bg-surface-3 px-1.5 text-[10.5px] text-faint">subagent</span>
        {/if}
      </div>
    {/if}
  </div>
{/if}
