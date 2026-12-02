<script lang="ts">
  // Settings → Updates: the two switches (saved at once in ~/.config/hlab/agent.json),
  // Check now, this copy's version and install kind, and a newer release if there is one.
  import { CircleAlert, MonitorDown, RefreshCw } from "@lucide/svelte";
  import { commands } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import { clock } from "$lib/chat/clock.svelte";
  import Section from "$lib/settings/parts/Section.svelte";
  import Toggle from "$lib/settings/parts/Toggle.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { statusText } from "./format";
  import UpdateDetails from "./UpdateDetails.svelte";

  const status = new Live(() => commands.updateStatus());
  const view = $derived(status.data);
  let saving = $state(false);
  let error = $state<string>();

  async function save(check: boolean, installAutomatically: boolean) {
    saving = true;
    error = await act(() => commands.updateSavePrefs(check, installAutomatically));
    saving = false;
    await status.refresh();
  }

  async function checkNow() {
    error = await act(() => commands.updateCheckNow());
  }
</script>

{#if status.error && !view}
  <div class="rounded-panel border border-line">
    <EmptyState icon={CircleAlert} title="Update settings could not be read" detail={status.error}>
      <Button variant="secondary" onclick={() => status.refresh()}>Try again</Button>
    </EmptyState>
  </div>
{:else if !view}
  <div class="space-y-4" aria-busy="true">
    <Skeleton class="h-40 w-full" />
    <Skeleton class="h-24 w-full" />
  </div>
{:else}
  <div class="space-y-4">
    <Section title="Automatic updates" icon={RefreshCw} detail={view.how}>
      {#if view.prefsProblem}
        <p class="selectable rounded-lg bg-danger/10 px-3 py-2 text-[12.5px] text-danger" role="alert">{view.prefsProblem}</p>
      {/if}
      <div class="flex items-start gap-4">
        <div class="min-w-0 flex-1">
          <p class="text-[12.5px] font-medium">Check for updates</p>
          <p class="text-[12px] text-muted">At startup and every 6 hours.</p>
        </div>
        <Toggle
          label="Check for updates"
          checked={view.check}
          disabled={saving || view.prefsProblem != null}
          onchange={(on) => save(on, view.installAutomatically)}
        />
      </div>
      <div class="flex items-start gap-4">
        <div class="min-w-0 flex-1">
          <p class="text-[12.5px] font-medium">Install updates automatically</p>
          <p class="text-[12px] text-muted">Only when no agent is working, or when you quit. Never while an agent works.</p>
        </div>
        <Toggle
          label="Install updates automatically"
          checked={view.installAutomatically}
          disabled={saving || view.prefsProblem != null}
          onchange={(on) => save(view.check, on)}
        />
      </div>
      {#snippet footer()}
        <div class="flex items-center gap-3">
          <p class="min-w-0 flex-1 truncate text-[12.5px] text-muted" aria-live="polite" title={statusText(view, clock.now)}>{statusText(view, clock.now)}</p>
          <Button size="sm" variant="secondary" busy={view.phase === "checking"} disabled={!view.canCheck} onclick={checkNow}>
            <RefreshCw size={13} />Check now
          </Button>
        </div>
        {#if error}<p class="mt-2 text-[12px] text-danger" role="alert">{error}</p>{/if}
        {#if view.error && !view.release}<p class="selectable mt-2 text-[12px] text-danger" role="alert">{view.error}</p>{/if}
      {/snippet}
    </Section>

    {#if view.release}
      <Section title="New version" icon={MonitorDown}>
        <UpdateDetails {view} />
      </Section>
    {/if}

    <Section title="This copy of hlab">
      <dl class="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-1.5 text-[12.5px]">
        <dt class="text-muted">Version</dt>
        <dd class="tabular-nums">{view.currentVersion}</dd>
        <dt class="text-muted">Installed as</dt>
        <dd>{view.installKind}</dd>
      </dl>
    </Section>
  </div>
{/if}
