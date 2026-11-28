<script lang="ts" generics="Id extends string">
  // A row of filters, one chosen. Arrow keys move between them, as in a radio group.
  type Chip = { filter: Id; label: string; count: number };
  let { chips, value, label, onchange }: { chips: Chip[]; value: Id; label: string; onchange: (filter: Id) => void } = $props();

  let buttons: HTMLButtonElement[] = $state([]);

  function onkeydown(event: KeyboardEvent, index: number) {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const next = (index + step + chips.length) % chips.length;
    const chip = chips[next];
    if (!chip) return;
    onchange(chip.filter);
    buttons[next]?.focus();
  }
</script>

<div role="radiogroup" aria-label={label} class="flex flex-wrap items-center gap-1 rounded-lg border border-line bg-surface-2 p-0.5">
  {#each chips as chip, index (chip.filter)}
    {@const chosen = chip.filter === value}
    <button
      bind:this={buttons[index]}
      type="button"
      role="radio"
      aria-checked={chosen}
      tabindex={chosen ? 0 : -1}
      class="flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[12.5px] font-medium transition-colors {chosen ? 'bg-surface-3 text-text shadow-panel' : 'text-muted hover:text-text'}"
      onclick={() => onchange(chip.filter)}
      onkeydown={(event) => onkeydown(event, index)}
    >
      {chip.label}
      <span class="tabular-nums {chosen ? 'text-muted' : 'text-faint'}">{chip.count}</span>
    </button>
  {/each}
</div>
