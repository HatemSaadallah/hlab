<script lang="ts">
  // Asking for a change to the approved workflow ("Change the workflow" on the board and
  // in Ctrl+K): the researcher says what should change, and a planner drafts it as a
  // revision to review. Nothing changes until it is approved.
  import { GitPullRequestArrow, Lock, PauseCircle, TriangleAlert } from "@lucide/svelte";
  import { Dialog } from "bits-ui";
  import { commands, type CreateStatus } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Keys from "./Keys.svelte";
  import { createUi, revisionRequest, toast } from "./state.svelte";

  let { status }: { status: CreateStatus | undefined } = $props();

  let busy = $state(false);
  let error = $state<string>();
  const blocked = $derived(status?.reviseBlocked ?? undefined);
  const canSend = $derived(revisionRequest.text.trim() !== "" && !blocked && !busy);

  async function send() {
    if (!canSend) return;
    busy = true;
    error = await act(() => commands.startRevision(revisionRequest.text));
    busy = false;
    if (error) return;
    revisionRequest.text = "";
    createUi.revisionOpen = false;
    ui.tab = "playbook";
    toast("The planner is drafting the change. Its review opens here when it is ready.");
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void send();
    }
  }

  function onOpenChange(open: boolean) {
    if (open || busy) return;
    createUi.revisionOpen = false;
    error = undefined;
  }
</script>

<Dialog.Root open={createUi.revisionOpen} {onOpenChange}>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-50 bg-black/50 backdrop-blur-[2px]" />
    <Dialog.Content
      class="fixed top-[12vh] left-1/2 z-50 w-[min(620px,calc(100vw-32px))] -translate-x-1/2 rounded-panel border border-line bg-surface p-5 shadow-panel outline-none"
    >
      <div class="flex items-start gap-3">
        <span class="grid size-9 shrink-0 place-items-center rounded-full bg-agent/15 text-agent"><GitPullRequestArrow size={17} /></span>
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-[15px] font-semibold">Change the workflow</Dialog.Title>
          <Dialog.Description class="mt-1 text-[13px] leading-relaxed text-muted">
            Say what should change{status?.workflow ? ` in “${status.workflow}”` : ""}: work to redo, steps to replace, remove or add, a rule for every agent. A planner drafts the change against where every substep stands, and you review it as a diff.
          </Dialog.Description>
        </div>
      </div>

      {#if blocked}
        <p role="status" class="mt-4 flex items-start gap-2 rounded-lg border border-warning/35 bg-warning/10 px-3 py-2.5 text-[12.5px] leading-relaxed">
          <TriangleAlert size={14} class="mt-0.5 shrink-0 text-warning" />{blocked}
        </p>
      {/if}

      <textarea
        bind:value={revisionRequest.text}
        {onkeydown}
        rows="6"
        aria-label="What should change"
        placeholder="For example: rewrite every finished code substep as Jupyter notebooks, and keep the cluster runs as they are"
        class="mt-4 block w-full resize-none rounded-lg border border-line bg-surface-2 px-3.5 py-3 text-[13.5px] leading-relaxed outline-none placeholder:text-faint focus:border-accent/60"
      ></textarea>

      <ul class="mt-3 space-y-1.5 text-[12.5px] text-muted">
        <li class="flex items-start gap-2"><PauseCircle size={13} class="mt-0.5 shrink-0 text-faint" />Substeps that have not started stay on hold until you approve or discard the change. Running agents and runs keep going.</li>
        <li class="flex items-start gap-2"><Lock size={13} class="mt-0.5 shrink-0 text-faint" />Nothing in the workflow changes until you approve the revision.</li>
      </ul>

      {#if error}<p role="alert" class="selectable mt-3 rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{error}</p>{/if}

      <div class="mt-5 flex items-center justify-end gap-2">
        <Keys keys={["Ctrl", "Enter"]} />
        <Button variant="ghost" disabled={busy} onclick={() => onOpenChange(false)}>Cancel</Button>
        <Button variant="primary" disabled={!canSend} {busy} onclick={send}>{busy ? "Starting the planner…" : "Draft the change"}</Button>
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
