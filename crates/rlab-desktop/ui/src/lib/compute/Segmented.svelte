<script lang="ts" generics="T extends string">
  // One choice out of a few, shown side by side. Arrow keys move between them.
  type Choice = { value: T; label: string; hint?: string };
  let { value = $bindable(), choices, label }: { value: T; choices: Choice[]; label: string } = $props();

  function onkeydown(event: KeyboardEvent) {
    const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : event.key === "ArrowLeft" || event.key === "ArrowUp" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const at = choices.findIndex((choice) => choice.value === value);
    const next = choices[(at + step + choices.length) % choices.length];
    if (!next) return;
    value = next.value;
    const group = event.currentTarget as HTMLElement;
    group.querySelector<HTMLElement>(`[data-value="${next.value}"]`)?.focus();
  }
</script>

<div role="radiogroup" aria-label={label} tabindex="-1" class="flex flex-wrap gap-1.5" {onkeydown}>
  {#each choices as choice (choice.value)}
    {@const on = choice.value === value}
    <button
      type="button"
      role="radio"
      aria-checked={on}
      data-value={choice.value}
      tabindex={on ? 0 : -1}
      class="rounded-lg border px-3 py-1.5 text-left transition-colors {on ? 'border-accent/60 bg-accent/12 text-text' : 'border-line bg-surface-2 text-muted hover:border-line-strong hover:text-text'}"
      onclick={() => (value = choice.value)}
    >
      <span class="block text-[12.5px] font-medium">{choice.label}</span>
      {#if choice.hint}<span class="block text-[11.5px] text-faint">{choice.hint}</span>{/if}
    </button>
  {/each}
</div>
