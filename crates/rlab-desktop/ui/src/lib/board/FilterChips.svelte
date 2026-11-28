<script lang="ts">
  // Narrow the board to substeps that need the researcher, are under way, are next or done.
  import { filters, type BoardFilter } from "./board";

  type Props = { value: BoardFilter; counts: Record<BoardFilter, number>; onchange: (filter: BoardFilter) => void };
  let { value, counts, onchange }: Props = $props();

  function look(id: BoardFilter): string {
    if (value === id) return "border-accent/50 bg-accent/15 text-accent";
    // Work waiting on the researcher stands out even before they filter for it.
    if (id === "attention" && counts.attention > 0) return "border-warning/35 text-warning hover:bg-warning/10";
    return "border-line text-muted hover:border-line-strong hover:text-text";
  }
</script>

<div class="flex flex-wrap gap-1" role="radiogroup" aria-label="Show">
  {#each filters as filter (filter.id)}
    {@const active = value === filter.id}
    <button
      type="button"
      role="radio"
      aria-checked={active}
      disabled={counts[filter.id] === 0 && filter.id !== "all" && !active}
      class="inline-flex h-6 items-center gap-1 rounded-full border px-2 text-[11.5px] font-medium transition-colors duration-150 disabled:opacity-40 {look(filter.id)}"
      onclick={() => onchange(active ? "all" : filter.id)}
    >
      {filter.label}
      <span class="tabular-nums opacity-75">{counts[filter.id]}</span>
    </button>
  {/each}
</div>
