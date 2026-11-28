<script lang="ts">
  // Reopen a done substep with what should change. Its agent continues its own
  // conversation with the notes, and the work is checked again.
  import { RotateCcw } from "@lucide/svelte";
  import { commands } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";

  let { cardId, onclose }: { cardId: string; onclose: () => void } = $props();
  let note = $state("");
  let busy = $state(false);
  let error = $state<string>();

  async function reopen() {
    if (busy || !note.trim()) return;
    busy = true;
    error = await act(() => commands.reopenSubstep(cardId, note));
    busy = false;
    if (!error) onclose();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void reopen();
    }
  }
</script>

<div class="rounded-xl border border-accent/30 bg-accent/[0.05] p-3.5">
  <p class="flex items-center gap-2 text-[13px] font-semibold"><RotateCcw size={14} class="text-accent" /> Reopen with notes</p>
  <p class="mt-0.5 text-[12px] text-muted">
    Say what should change. Its agent picks this up in its own conversation, and the work goes through the independent check again.
  </p>
  <!-- svelte-ignore a11y_autofocus -->
  <textarea
    bind:value={note}
    {onkeydown}
    autofocus
    rows="3"
    aria-label="What should change"
    placeholder="e.g. Use five seeds instead of three, and report the spread."
    class="mt-2.5 block w-full resize-y rounded-lg border border-line bg-surface px-3 py-2 text-[13px] outline-none placeholder:text-faint focus:border-accent/60"
  ></textarea>
  {#if error}<p role="alert" class="mt-1.5 text-[12px] text-danger">{error}</p>{/if}
  <div class="mt-2.5 flex items-center gap-2">
    <span class="flex-1 text-[11.5px] text-faint">Ctrl+Enter to reopen · Escape to cancel</span>
    <Button size="sm" variant="ghost" onclick={onclose}>Cancel</Button>
    <Button size="sm" variant="primary" {busy} disabled={!note.trim()} onclick={reopen}>Reopen</Button>
  </div>
</div>
