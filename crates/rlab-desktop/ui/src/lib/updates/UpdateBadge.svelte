<script lang="ts">
  // Top-bar badge: "Update to 0.4.0" while a newer version waits, "Updated to 0.4.0"
  // after one installed. Opens the release notes and the one action available.
  import { ArrowUpCircle, CircleCheck, Settings } from "@lucide/svelte";
  import { Popover } from "bits-ui";
  import { commands } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import { openSettings } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import UpdateDetails from "./UpdateDetails.svelte";

  const status = new Live(() => commands.updateStatus());
  const view = $derived(status.data);
  const badge = $derived(view?.badge);
  let open = $state(false);
  let error = $state<string>();

  async function dismiss() {
    error = await act(() => commands.updateDismiss());
    if (!error) open = false;
  }

  function settings() {
    open = false;
    openSettings("updates");
  }
</script>

{#if view && badge}
  <Popover.Root bind:open>
    <Popover.Trigger
      class="inline-flex h-7 items-center gap-1.5 rounded-full px-2.5 text-[12px] font-medium transition-[filter,background] hover:brightness-110 data-[state=open]:brightness-110 {badge.done
        ? 'bg-success/15 text-success'
        : 'bg-accent/15 text-accent'}"
      aria-label="{badge.label}. Show what changed"
    >
      {#if badge.done}<CircleCheck size={13} />{:else}<ArrowUpCircle size={13} />{/if}
      <span class="whitespace-nowrap">{badge.label}</span>
    </Popover.Trigger>
    <Popover.Portal>
      <Popover.Content
        align="end"
        sideOffset={6}
        collisionPadding={12}
        class="z-50 w-[440px] max-w-[calc(100vw-24px)] rounded-panel border border-line-strong bg-surface p-4 shadow-panel outline-none"
      >
        {#if view.release}
          <UpdateDetails {view} />
        {:else if view.justUpdated}
          <div class="space-y-3">
            <p class="flex items-center gap-2 text-[13.5px] font-semibold"><CircleCheck size={15} class="text-success" />Assay was updated to {view.justUpdated}</p>
            <p class="text-[12.5px] text-muted">Your projects, agents and settings are as you left them.</p>
            <Button size="sm" variant="secondary" onclick={dismiss}>Dismiss</Button>
            {#if error}<p class="text-[12px] text-danger" role="alert">{error}</p>{/if}
          </div>
        {/if}
        <div class="mt-3 flex items-center border-t border-line pt-2.5">
          <span class="text-[12px] text-faint">{view.installKind}</span>
          <span class="flex-1"></span>
          <button type="button" class="inline-flex items-center gap-1.5 rounded-md px-1.5 py-0.5 text-[12px] text-muted hover:bg-surface-2 hover:text-text" onclick={settings}>
            <Settings size={12} />Update settings
          </button>
        </div>
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
{/if}
