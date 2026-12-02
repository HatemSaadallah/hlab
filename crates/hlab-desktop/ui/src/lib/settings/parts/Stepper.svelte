<script lang="ts">
  // − value + with the ends disabled at the bounds.
  import { Minus, Plus } from "@lucide/svelte";

  type Props = { label: string; display: string; atMin: boolean; atMax: boolean; down: () => void; up: () => void };
  let { label, display, atMin, atMax, down, up }: Props = $props();
  const button =
    "grid size-8 place-items-center text-muted transition-colors hover:bg-surface-3 hover:text-text disabled:pointer-events-none disabled:opacity-35";
</script>

<div class="inline-flex items-center overflow-hidden rounded-lg border border-line bg-surface-2" role="group" aria-label={label}>
  <button type="button" class={button} disabled={atMin} onclick={down} aria-label="Less {label.toLowerCase()}"><Minus size={14} /></button>
  <output class="min-w-16 border-x border-line px-2 text-center text-[13px] font-medium tabular-nums" aria-live="polite">{display}</output>
  <button type="button" class={button} disabled={atMax} onclick={up} aria-label="More {label.toLowerCase()}"><Plus size={14} /></button>
</div>
