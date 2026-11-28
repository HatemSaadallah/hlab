<script lang="ts">
  // One conversation entry, drawn the same in a substep's feed and in the project chat.
  import { Check, CircleAlert, Dot, Info, MessageCircleQuestion, X } from "@lucide/svelte";
  import type { ChatEntry } from "$lib/ipc/bindings";
  import Markdown from "./Markdown.svelte";
  import Spinner from "./Spinner.svelte";

  let { entry }: { entry: ChatEntry } = $props();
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
  <div class="group flex min-w-0 items-center gap-2 text-[12px] text-muted" data-entry="tool" title={entry.detail || undefined}>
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
    {#if entry.detail && entry.detail !== entry.description}
      <span class="min-w-0 truncate font-mono text-[11.5px] text-faint">{entry.detail}</span>
    {/if}
    {#if entry.nested}
      <span class="ml-auto shrink-0 rounded bg-surface-3 px-1.5 text-[10.5px] text-faint">subagent</span>
    {/if}
  </div>
{/if}
