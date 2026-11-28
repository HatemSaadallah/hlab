<script lang="ts" generics="T">
  // Loading, failed and blocked states for a popover's data, then its controls.
  import { TriangleAlert } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import type { Live } from "$lib/ipc/live.svelte";
  import { openSettings } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";

  type Props = { live: Live<T>; blocked?: string | null; children: Snippet<[T]> };
  let { live, blocked, children }: Props = $props();
</script>

{#if live.data === undefined}
  {#if live.error}
    <p role="alert" class="selectable m-4 rounded-lg bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{live.error}</p>
  {:else}
    <div class="space-y-3 p-4" aria-busy="true">
      <Skeleton class="h-3 w-28" />
      <Skeleton class="h-8 w-full" />
      <Skeleton class="h-3 w-36" />
      <Skeleton class="h-8 w-3/4" />
    </div>
  {/if}
{:else}
  {#if blocked}
    <div role="alert" class="mx-4 mt-4 flex items-start gap-2.5 rounded-lg border border-danger/30 bg-danger/8 px-3 py-2.5 text-[12.5px]">
      <TriangleAlert size={15} class="mt-0.5 shrink-0 text-danger" />
      <div class="min-w-0 flex-1 space-y-2">
        <p class="selectable text-text">{blocked}</p>
        <Button size="sm" variant="secondary" onclick={() => openSettings("project")}>Open project settings</Button>
      </div>
    </div>
  {/if}
  {@render children(live.data)}
{/if}
