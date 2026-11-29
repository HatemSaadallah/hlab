<script lang="ts">
  // The disk the account's home folder is on, and how much Assay's work folder holds.
  import { HardDrive } from "@lucide/svelte";
  import type { StorageView } from "$lib/ipc/bindings";
  import Panel from "$lib/ui/Panel.svelte";
  import { toneText } from "$lib/ui/tone";
  import Bar from "./Bar.svelte";
  import { bytes, tone } from "./format";

  let { storage, workdirBytes }: { storage: StorageView | null; workdirBytes: number | null } = $props();
</script>

<Panel title="Storage">
  {#if storage}
    <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
      <span class="flex min-w-0 items-center gap-2 text-[12.5px]">
        <HardDrive size={14} class="shrink-0 text-muted" />
        <span class="selectable truncate font-mono text-[12px]" title={storage.mount}>{storage.mount}</span>
      </span>
      <Bar class="min-w-32 flex-1" share={(storage.usedBytes ?? 0) / Math.max(1, storage.sizeBytes ?? 0)} tone={storage.tone} label="Disk used" />
      <span class="text-[12.5px] tabular-nums">
        <span class={toneText[tone[storage.tone]]}>{bytes(storage.usedBytes)}</span>
        <span class="text-muted">of {bytes(storage.sizeBytes)} used</span>
      </span>
    </div>
  {:else}
    <p class="text-[12.5px] text-muted">The cluster did not say which disk the home folder is on.</p>
  {/if}
  <p class="mt-3 text-[12.5px]">
    {#if workdirBytes != null}
      Your Assay folder holds <span class="font-medium tabular-nums">{bytes(workdirBytes)}</span>.
    {:else}
      <span class="text-muted">The Assay work folder is not there yet; the first run creates it.</span>
    {/if}
  </p>
  <p class="mt-1 text-[11.5px] text-faint">This is the whole disk, shared with other users; Assay does not read per-user quotas yet.</p>
</Panel>
