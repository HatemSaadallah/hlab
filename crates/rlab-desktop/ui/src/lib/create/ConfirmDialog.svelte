<script lang="ts">
  // The one confirmation for destructive or far-reaching actions (abandon, stop all,
  // discard, approve). Errors stay in the dialog so the researcher sees what failed.
  import { TriangleAlert } from "@lucide/svelte";
  import { AlertDialog } from "bits-ui";
  import Button from "$lib/ui/Button.svelte";
  import { createUi } from "./state.svelte";

  let busy = $state(false);
  let error = $state<string>();
  const shown = $derived(createUi.confirmation);

  function close() {
    createUi.confirmation = undefined;
    error = undefined;
  }

  async function confirm() {
    if (!shown) return;
    busy = true;
    error = await shown.run();
    busy = false;
    if (!error) close();
  }
</script>

<AlertDialog.Root open={shown !== undefined} onOpenChange={(open) => !open && !busy && close()}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="fixed inset-0 z-50 bg-black/50 backdrop-blur-[2px] data-[state=open]:animate-[fade-in_120ms_ease-out]" />
    <AlertDialog.Content
      class="fixed top-1/2 left-1/2 z-50 w-[min(440px,calc(100vw-32px))] -translate-x-1/2 -translate-y-1/2 rounded-panel border border-line bg-surface p-5 shadow-panel outline-none data-[state=open]:animate-[pop-in_140ms_ease-out]"
    >
      {#if shown}
        <div class="flex gap-3">
          {#if shown.danger}
            <div class="grid size-9 shrink-0 place-items-center rounded-full bg-danger/12 text-danger"><TriangleAlert size={17} /></div>
          {/if}
          <div class="min-w-0 flex-1">
            <AlertDialog.Title class="text-[14.5px] font-semibold">{shown.title}</AlertDialog.Title>
            <AlertDialog.Description class="mt-1.5 text-[13px] leading-relaxed text-muted">{shown.detail}</AlertDialog.Description>
          </div>
        </div>
        {#if error}
          <p role="alert" class="selectable mt-4 rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{error}</p>
        {/if}
        <div class="mt-5 flex justify-end gap-2">
          <AlertDialog.Cancel disabled={busy}>
            {#snippet child({ props })}<Button {...props} variant="ghost">Cancel</Button>{/snippet}
          </AlertDialog.Cancel>
          <AlertDialog.Action onclick={confirm}>
            {#snippet child({ props })}<Button {...props} variant={shown.danger ? "danger" : "primary"} {busy}>{shown.confirmLabel}</Button>{/snippet}
          </AlertDialog.Action>
        </div>
      {/if}
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<style>
  @keyframes -global-fade-in {
    from {
      opacity: 0;
    }
  }
  @keyframes -global-pop-in {
    from {
      opacity: 0;
      scale: 0.98;
    }
  }
</style>
