<script lang="ts">
  // A message box: text that grows with what is typed, files to attach, and a send button.
  // Enter sends, Shift+Enter starts a new line.
  import { Paperclip, SendHorizontal } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import { tick } from "svelte";
  import { commands, type ChatAttachment } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import AttachmentChips from "./AttachmentChips.svelte";
  import { pickMore } from "./attachments";
  import {
    caretOnFirstLine,
    caretOnLastLine,
    isSubmitKey,
    mayPasteImage,
    stepHistory,
    type HistoryCursor,
    type SubmitOutcome,
  } from "./composer";

  type Props = {
    placeholder: string;
    submitLabel?: string;
    hint?: string | null;
    /** Sending an empty box means something (starting a stopped agent). */
    allowEmpty?: boolean;
    onsubmit: (text: string, attachments: string[]) => Promise<SubmitOutcome>;
    actions?: Snippet;
    label?: string;
    /** Each change puts the cursor in the box (0 leaves it alone). */
    focusOn?: number;
    /** Previously sent messages (oldest first) for Up/Down arrow recall. */
    history?: readonly string[];
  };
  let { placeholder, submitLabel = "Send", hint, allowEmpty = false, onsubmit, actions, label = "Message", focusOn = 0, history = [] }: Props = $props();

  let text = $state("");
  let attachments = $state<ChatAttachment[]>([]);
  let busy = $state(false);
  let error = $state<string>();
  let box: HTMLTextAreaElement | undefined = $state();
  let recentSent = $state<string[]>([]);
  let cursor = $state<HistoryCursor>({ index: null, draft: "" });

  const combinedHistory = $derived.by(() => {
    const out = history.filter((item) => item.trim() !== "");
    for (const item of recentSent) {
      if (out[out.length - 1] !== item) out.push(item);
    }
    return out;
  });

  const empty = $derived(text.trim() === "" && attachments.length === 0);

  $effect(() => {
    if (focusOn > 0) box?.focus();
  });

  function clearDraft() {
    text = "";
    attachments = [];
    error = undefined;
    cursor = { index: null, draft: "" };
  }

  /** Forget the draft and session history, e.g. when the conversation changes. */
  export function clear() {
    clearDraft();
    recentSent = [];
  }

  async function submit() {
    if (busy || (empty && !allowEmpty)) return;
    const sent = text.trim();
    busy = true;
    error = undefined;
    const outcome = await onsubmit(text, attachments.map((file) => file.path));
    busy = false;
    if (outcome === "sent") {
      if (sent !== "" && recentSent[recentSent.length - 1] !== sent) recentSent = [...recentSent, sent];
      clearDraft();
    } else if (outcome !== "kept") error = outcome.error;
    box?.focus();
  }

  async function attach() {
    error = undefined;
    const picked = await pickMore(attachments);
    if (Array.isArray(picked)) attachments = picked;
    else error = picked.error;
  }

  /** An image on the clipboard is attached (saved into the project) instead of pasted as text. */
  async function onpaste(event: ClipboardEvent) {
    const data = event.clipboardData;
    const types = data ? [...data.items].map((item) => item.type) : [];
    if (!mayPasteImage(types, data?.getData("text/plain") ?? "")) return;
    event.preventDefault();
    error = undefined;
    const pasted = await commands.pasteClipboardImage();
    if (pasted.status === "error") {
      error = pasted.error;
      return;
    }
    const image = pasted.data;
    if (image && !attachments.some((file) => file.path === image.path)) attachments = [...attachments, image];
  }

  function onkeydown(event: KeyboardEvent) {
    if (isSubmitKey(event)) {
      event.preventDefault();
      void submit();
      return;
    }
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.isComposing || !box) return;
    if (event.key === "ArrowUp" && caretOnFirstLine(text, box.selectionStart, box.selectionEnd)) {
      const next = stepHistory(combinedHistory, cursor, text, "up");
      if (!next) return;
      event.preventDefault();
      cursor = next.cursor;
      text = next.text;
      void tick().then(() => box?.setSelectionRange(text.length, text.length));
    } else if (event.key === "ArrowDown" && cursor.index !== null && caretOnLastLine(text, box.selectionStart, box.selectionEnd)) {
      const next = stepHistory(combinedHistory, cursor, text, "down");
      if (!next) return;
      event.preventDefault();
      cursor = next.cursor;
      text = next.text;
      void tick().then(() => box?.setSelectionRange(text.length, text.length));
    }
  }

  function oninput() {
    if (cursor.index !== null) cursor = { index: null, draft: "" };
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
    <AttachmentChips class="px-2.5 pt-2.5" files={attachments} onremove={(path) => (attachments = attachments.filter((other) => other.path !== path))} />
  {/if}
  <textarea
    bind:this={box}
    bind:value={text}
    {onkeydown}
    {oninput}
    {onpaste}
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
      title="Attach files (or paste an image with Ctrl+V)"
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
