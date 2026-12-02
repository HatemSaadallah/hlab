<script lang="ts">
  // While a substep waits for its independent check: why the checker could not run, and
  // the choice to retry it or skip it (recorded as skipped, never as passed).
  import { ShieldAlert } from "@lucide/svelte";
  import { commands, type CheckControls } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";

  let { cardId, check }: { cardId: string; check: CheckControls } = $props();
  let confirming = $state(false);
  let busy = $state<"retry" | "skip">();
  let error = $state<string>();

  async function retry() {
    busy = "retry";
    error = await act(() => commands.retryCheck(cardId));
    busy = undefined;
  }

  async function skip() {
    busy = "skip";
    error = await act(() => commands.skipCheck(cardId));
    busy = undefined;
    confirming = false;
  }
</script>

<div class="rounded-xl border border-line bg-surface-2 px-3.5 py-2.5">
  {#if check.error && !check.running}
    <p class="flex items-start gap-2 text-[12.5px] text-danger">
      <ShieldAlert size={14} class="mt-0.5 shrink-0" />
      <span class="selectable">The checker could not run: {check.error}</span>
    </p>
  {/if}
  {#if confirming}
    <div class="flex flex-wrap items-center gap-2 {check.error && !check.running ? 'mt-2' : ''}">
      <p class="min-w-0 flex-1 text-[12.5px]">
        Mark it done without its independent check? It is recorded as skipped, never as passed.
      </p>
      <Button size="sm" variant="ghost" onclick={() => (confirming = false)}>Keep waiting</Button>
      <Button size="sm" variant="danger" busy={busy === "skip"} onclick={skip}>Skip the check</Button>
    </div>
  {:else}
    <div class="flex flex-wrap items-center justify-end gap-2 {check.error && !check.running ? 'mt-2' : ''}">
      <p class="min-w-0 flex-1 text-[12px] text-muted">
        {check.running ? "The checker is reviewing its work." : "It moves on once the independent check passes."}
      </p>
      {#if check.error && !check.running}
        <Button size="sm" busy={busy === "retry"} onclick={retry}>Retry check</Button>
      {/if}
      <Button size="sm" variant="ghost" onclick={() => (confirming = true)}>Skip the check…</Button>
    </div>
  {/if}
  {#if error}<p role="alert" class="mt-2 text-[12px] text-danger">{error}</p>{/if}
</div>
