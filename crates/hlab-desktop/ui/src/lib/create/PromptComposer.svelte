<script lang="ts">
  // Plan from prompt (Ctrl+Shift+P), and the first thing a new project shows: describe
  // the goal once, attach files, and the planner drafts a workflow to review.
  import { ArrowRight, Lock, Paperclip, Sparkles, TriangleAlert, X } from "@lucide/svelte";
  import { tick } from "svelte";
  import { commands, type CreateStatus } from "$lib/ipc/bindings";
  import { act, type Live } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { mayPasteImage } from "$lib/chat/composer";
  import AttachmentChips from "./AttachmentChips.svelte";
  import HowItWorks from "./HowItWorks.svelte";
  import Keys from "./Keys.svelte";
  import { pickerError, pickFiles } from "./pickers";
  import { firstBlank, STARTERS } from "./starters";
  import { dialogOpen, draft } from "./state.svelte";

  let { status }: { status: Live<CreateStatus> } = $props();

  let busy = $state(false);
  let error = $state<string>();
  let textarea = $state<HTMLTextAreaElement>();
  const current = $derived(status.data);
  const first = $derived(current?.emptyProject ?? false);
  const blocked = $derived(current?.planBlocked ?? undefined);
  const canSend = $derived((draft.text.trim() !== "" || draft.attachments.length > 0) && !blocked && !busy);

  let focused = false;
  $effect(() => {
    if (!textarea || focused) return;
    focused = true;
    textarea.focus();
  });

  /** Add `paths` to what goes with the prompt, described as the planner will get them. */
  async function addFiles(paths: string[]) {
    const result = await commands.describeAttachments([...draft.attachments.map((known) => known.path), ...paths]);
    if (result.status === "ok") draft.attachments = result.data;
    else error = result.error;
  }

  /** An image on the clipboard is attached (saved into the project) instead of pasted as text. */
  async function onpaste(event: ClipboardEvent) {
    const data = event.clipboardData;
    const types = data ? [...data.items].map((item) => item.type) : [];
    if (!mayPasteImage(types, data?.getData("text/plain") ?? "")) return;
    event.preventDefault();
    error = undefined;
    const pasted = await commands.pasteClipboardImage();
    if (pasted.status === "error") error = pasted.error;
    else if (pasted.data) await addFiles([pasted.data.path]);
  }

  async function attach() {
    let picked: string[];
    try {
      picked = await pickFiles("Attach");
    } catch (err) {
      error = pickerError(err);
      return;
    }
    if (picked.length === 0) return;
    await addFiles(picked);
  }

  function remove(path: string) {
    draft.attachments = draft.attachments.filter((attachment) => attachment.path !== path);
  }

  async function useStarter(text: string) {
    draft.text = text;
    await tick();
    textarea?.focus();
    const blank = firstBlank(text);
    if (blank) textarea?.setSelectionRange(blank[0], blank[1]);
  }

  async function generate() {
    if (busy) return;
    busy = true;
    const paths = draft.attachments.map((attachment) => attachment.path);
    error = await act(() => commands.createPlan(draft.text, paths));
    busy = false;
    if (error) return;
    draft.text = "";
    draft.attachments = [];
    ui.create = "closed";
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      if (canSend) void generate();
    }
  }

  function onwindowkey(event: KeyboardEvent) {
    if (event.key === "Escape" && !first && !dialogOpen()) ui.create = "closed";
  }
</script>

<svelte:window onkeydown={onwindowkey} />

<div class="relative mx-auto flex w-full max-w-[780px] flex-col gap-6 px-8 pt-14 pb-10">
  <header class="flex items-start gap-4">
    <div class="min-w-0 flex-1">
      <p class="flex items-center gap-1.5 text-[12px] font-semibold tracking-wide text-accent uppercase"><Sparkles size={13} />{first ? "Your first workflow" : "New plan"}</p>
      <h1 class="mt-2 text-[24px] font-semibold tracking-tight">What should we research?</h1>
      <p class="mt-1.5 max-w-xl text-[13.5px] leading-relaxed text-muted">Describe the goal once. The planner drafts major steps and substeps for you to review and adjust.</p>
    </div>
    {#if current && !first}
      <Button variant="ghost" onclick={() => (ui.create = "closed")}><X size={15} />Cancel<Keys keys={["Esc"]} /></Button>
    {/if}
  </header>

  {#if blocked}
    <div role="status" class="flex items-start gap-2.5 rounded-lg border border-warning/35 bg-warning/10 px-3.5 py-3 text-[13px]">
      <TriangleAlert size={15} class="mt-0.5 shrink-0 text-warning" />
      <p class="leading-relaxed">{blocked}</p>
    </div>
  {/if}

  <div class="rounded-panel border bg-surface shadow-panel transition-[border-color,box-shadow] focus-within:border-accent/70 focus-within:ring-2 focus-within:ring-accent/20 {error ? 'border-danger/50' : 'border-line'}">
    {#if status.loading}
      <div class="space-y-2.5 p-5"><Skeleton class="h-4 w-3/4" /><Skeleton class="h-4 w-1/2" /><Skeleton class="h-40 w-full" /></div>
    {:else}
      <textarea
        bind:this={textarea}
        bind:value={draft.text}
        {onkeydown}
        {onpaste}
        rows="9"
        aria-label="What to research"
        placeholder="Describe the task, goals, constraints, and any important context"
        class="block max-h-[52vh] min-h-[200px] w-full resize-none bg-transparent px-5 pt-4 pb-2 text-[14px] leading-relaxed outline-none [field-sizing:content] placeholder:text-faint focus-visible:outline-none!"
      ></textarea>
      <div class="flex flex-col gap-3 px-4 pt-1 pb-3">
        <AttachmentChips attachments={draft.attachments} onremove={remove} />
        <div class="flex items-center gap-2">
          <Button size="sm" variant="ghost" onclick={attach}><Paperclip size={14} />Attach files</Button>
          <span
            class="hidden min-w-0 truncate text-[11.5px] text-faint sm:inline"
            title="Files and images are passed to the planner as local paths."
          >Files and images are passed to the planner as local paths.</span>
          <span class="flex-1"></span>
          <Keys keys={["Ctrl", "Enter"]} />
          <Button variant="primary" disabled={!canSend} {busy} onclick={generate}>
            {busy ? "Starting the planner…" : "Generate plan"}
            {#if !busy}<ArrowRight size={15} />{/if}
          </Button>
        </div>
      </div>
    {/if}
  </div>

  {#if error}<p role="alert" class="selectable -mt-3 text-[12.5px] text-danger">{error}</p>{/if}

  <p class="-mt-2 flex items-center gap-1.5 text-[12.5px] text-muted"><Lock size={12} />No work starts until you approve the proposed workflow.</p>

  {#if draft.text.trim() === "" && !blocked}
    <div class="flex flex-wrap items-center gap-2">
      <span class="text-[12px] text-faint">Start from</span>
      {#each STARTERS as starter (starter.label)}
        <button
          type="button"
          class="rounded-full border border-line bg-surface px-3 py-1 text-[12.5px] text-muted transition-colors hover:border-accent/50 hover:text-text"
          onclick={() => useStarter(starter.text)}
        >
          {starter.label}
        </button>
      {/each}
    </div>
  {/if}

  {#if first}<HowItWorks />{/if}
</div>
