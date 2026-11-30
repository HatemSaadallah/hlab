<script lang="ts">
  // Why there is nothing to show yet: the VPN is closed, the read failed, it never started,
  // or it is under way.
  import { LockKeyhole, PlugZap } from "@lucide/svelte";
  import type { ReadInfo } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";

  type Props = { read: ReadInfo; what: string; vpn: string | null; onretry: () => void; skeleton?: "cluster" | "lines"; via?: string };
  let { read, what, vpn, onretry, skeleton = "lines", via = "over SSH" }: Props = $props();
</script>

{#if read.state === "needs-vpn"}
  <div class="flex items-start gap-3 rounded-panel border border-warning/30 bg-warning/5 p-5">
    <span class="grid size-9 shrink-0 place-items-center rounded-lg bg-warning/15 text-warning"><LockKeyhole size={17} /></span>
    <div class="min-w-0">
      <p class="text-[13.5px] font-medium">Connect the VPN to read {what}</p>
      <p class="mt-1 text-[12.5px] leading-relaxed text-muted">
        It sits behind its {vpn ?? ""} VPN, which is not connected, and the host did not answer directly. Connect the VPN above (or press Check again on a direct campus network); Assay reads it as soon as it is reachable.
      </p>
    </div>
  </div>
{:else if read.state === "failed"}
  <div role="alert" class="flex items-start gap-3 rounded-panel border border-danger/30 bg-danger/5 p-5">
    <span class="grid size-9 shrink-0 place-items-center rounded-lg bg-danger/15 text-danger"><PlugZap size={17} /></span>
    <div class="min-w-0 flex-1">
      <p class="text-[13.5px] font-medium">Could not read {what}</p>
      <p class="selectable mt-1 text-[12.5px] leading-relaxed break-words text-muted">{read.error}</p>
      <Button class="mt-3" size="sm" onclick={onretry}>Try again</Button>
    </div>
  </div>
{:else if read.state === "not-read"}
  <div class="flex items-start gap-3 rounded-panel border border-line bg-surface p-5">
    <div class="min-w-0 flex-1">
      <p class="text-[13.5px] font-medium">Not read yet</p>
      <p class="mt-1 text-[12.5px] leading-relaxed text-muted">Assay has not read {what}{via ? ` ${via}` : ""} yet.</p>
      <Button class="mt-3" size="sm" onclick={onretry}>Read now</Button>
    </div>
  </div>
{:else}
  <div class="space-y-3" aria-busy="true">
    <p class="text-[12.5px] text-muted">Reading {what}{via ? ` ${via}` : ""}…</p>
    {#if skeleton === "cluster"}
      <div class="grid grid-cols-2 gap-3 @3xl:grid-cols-4">
        {#each [0, 1, 2, 3] as tile (tile)}<Skeleton class="h-28" />{/each}
      </div>
      <Skeleton class="h-36" />
    {:else}
      <Skeleton class="h-16" />
    {/if}
  </div>
{/if}
