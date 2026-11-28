<script lang="ts">
  // A message box: text that grows with what is typed, files to attach, and a send button.
  // Enter sends, Shift+Enter starts a new line.
  import { open } from "@tauri-apps/plugin-dialog";
  import { FileText, Image, Paperclip, SendHorizontal, X } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import { commands, type ChatAttachment } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import { isSubmitKey, type SubmitOutcome } from "./composer";

  type Props = {
    placeholder: string;
    submitLabel?: string;
    hint?: string | null;
    /** Sending an empty box means something (starting a stopped agent). */
    allowEmpty?: boolean;
    onsubmit: (text: string, attachments: string[]) => Promise<SubmitOutcome>;
    actions?: Snippet;
    label?: string;
  };
  let { placeholder, submitLabel = "Send", hint, allowEmpty = false, onsubmit, actions, label = "Message" }: Props = $props();

  let text = $state("");
  let attachments = $state<ChatAttachment[]>([]);
  let busy = $state(false);
  let error = $state<string>();
  let box: HTMLTextAreaElement | undefined = $state();

  const empty = $derived(text.trim() === "" && attachments.length === 0);

  /** Forget the draft, e.g. when the conversation changes. */
  export function clear() {
    text = "";
    attachments = [];
    error = undefined;
  }

  async function submit() {
    if (busy || (empty && !allowEmpty)) return;
    busy = true;
    error = undefined;
    const outcome = await onsubmit(text, attachments.map((file) => file.path));
    busy = false;
    if (outcome === "sent") clear();
    else if (outcome !== "kept") error = outcome.error;
    box?.focus();
  }

  async function attach() {
    error = undefined;
    try {
      const picked = await open({ multiple: true, title: "Attach files" });
      if (!picked) return;
      const paths = [...attachments.map((file) => file.path), ...(Array.isArray(picked) ? picked : [picked])];
      const described = await commands.describeChatAttachments(paths);
      if (described.status === "ok") attachments = described.data;
      else error = described.error;
    } catch (err) {
      error = `The file picker failed: ${err instanceof Error ? err.message : String(err)}`;
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (!isSubmitKey(event)) return;
    event.preventDefault();
    void submit();
  }

  function grow() {
    if (!box) return;
    box.style.height = "auto";
    box.style.height = `${Math.min(box.scrollHeight, 200)}px`;
  }

  $effect(() => {
    void text;
    grow();
  });
</script>

<div class="rounded-xl border border-line bg-surface-2 transition-colors focus-within:border-accent/50">
  {#if attachments.length > 0}
    <ul class="flex flex-wrap gap-1.5 px-2.5 pt-2.5" aria-label="Attached files">
      {#each attachments as file (file.path)}
        <li class="flex max-w-[220px] items-center gap-1.5 rounded-md border border-line bg-surface px-2 py-1 text-[12px]" title={file.path}>
          {#if file.image}<Image size={13} class="shrink-0 text-info" />{:else}<FileText size={13} class="shrink-0 text-muted" />{/if}
          <span class="truncate">{file.name}</span>
          <button
            type="button"
            class="grid size-4 shrink-0 place-items-center rounded text-faint hover:bg-surface-3 hover:text-text"
            aria-label={`Remove ${file.name}`}
            onclick={() => (attachments = attachments.filter((other) => other.path !== file.path))}
          >
            <X size={12} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <textarea
    bind:this={box}
    bind:value={text}
    {onkeydown}
    {placeholder}
    aria-label={label}
    rows="1"
    class="block max-h-[200px] w-full resize-none bg-transparent px-3 pt-2.5 pb-1 text-[13px] leading-relaxed outline-none placeholder:text-faint"
  ></textarea>
  <div class="flex items-center gap-1.5 px-2 pb-2">
    <button
      type="button"
      class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-3 hover:text-text"
      aria-label="Attach files"
      title="Attach files"
      onclick={attach}
    >
      <Paperclip size={15} />
    </button>
    <span class="min-w-0 flex-1 truncate text-[11.5px] text-faint">{hint ?? "Enter to send · Shift+Enter for a new line"}</span>
    {@render actions?.()}
    <Button variant="primary" size="sm" {busy} disabled={empty && !allowEmpty} onclick={submit}>
      {submitLabel}
      {#if !busy}<SendHorizontal size={13} />{/if}
    </Button>
  </div>
</div>
{#if error}<p role="alert" class="mt-1.5 text-[12px] text-danger">{error}</p>{/if}
