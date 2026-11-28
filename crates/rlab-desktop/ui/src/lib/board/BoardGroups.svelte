<script lang="ts">
  // The workflow's major steps as foldable groups, each with its colour and its substeps.
  import { ChevronRight } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import type { BoardGroup } from "$lib/ipc/bindings";
  import { theme } from "$lib/shell/theme.svelte";
  import { folds, toggleGroup } from "./folds.svelte";
  import { own } from "./own";
  import { majorColor } from "./substep";
  import SubstepRow from "./SubstepRow.svelte";

  type Props = {
    groups: BoardGroup[];
    selected: string | null;
    /** While searching or filtering, every matching group shows open. */
    expandAll: boolean;
    onselect: (cardId: string) => void;
  };
  let { groups, selected, expandAll, onselect }: Props = $props();
</script>

{#each groups as group (group.id)}
  {@const open = expandAll || !own(folds.groups, group.id)}
  <section class="mt-1" aria-label={group.title}>
    <button
      type="button"
      class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-surface-2"
      aria-expanded={open}
      disabled={expandAll}
      onclick={() => toggleGroup(group.id)}
    >
      <ChevronRight size={13} class="shrink-0 text-faint transition-transform duration-200 {open ? 'rotate-90' : ''}" />
      <span class="size-2.5 shrink-0 rounded-[3px]" style:background={majorColor(group.index, theme.current)}></span>
      <span class="min-w-0 flex-1 truncate text-[12.5px] font-semibold" title={group.title}>{group.title}</span>
      {#if expandAll}
        <span class="shrink-0 text-[11.5px] text-faint tabular-nums" title="{group.substeps.length} matching">{group.substeps.length}</span>
      {:else}
        <span class="shrink-0 text-[11.5px] text-faint tabular-nums" title="{group.done} of {group.substeps.length} done">
          {group.done}/{group.substeps.length}
        </span>
      {/if}
    </button>
    {#if open}
      <ul class="pb-1 pl-2" transition:slide={{ duration: 160 }}>
        {#each group.substeps as row (row.cardId)}
          <li><SubstepRow {row} selected={row.cardId === selected} {onselect} /></li>
        {/each}
      </ul>
    {/if}
  </section>
{/each}
