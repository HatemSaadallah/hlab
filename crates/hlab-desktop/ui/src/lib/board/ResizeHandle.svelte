<script lang="ts">
  // A bar under a panel: drag it up or down to change the panel's height, use the arrow
  // keys (Shift for bigger steps), or double-click to fit what the panel holds.
  import { GripHorizontal } from "@lucide/svelte";

  type Props = { label: string; value: number; fit: number; onresize: (height: number) => void };
  let { label, value, fit, onresize }: Props = $props();

  let start: { y: number; height: number } | null = $state(null);
  /** What the panel shows: it never grows past what it holds. */
  const shown = $derived(Math.min(value, fit));

  function down(event: PointerEvent) {
    if (event.button !== 0) return;
    start = { y: event.clientY, height: shown };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    event.preventDefault();
  }

  function move(event: PointerEvent) {
    if (start) onresize(start.height + event.clientY - start.y);
  }

  function up() {
    start = null;
  }

  function key(event: KeyboardEvent) {
    const step = event.shiftKey ? 80 : 20;
    if (event.key === "ArrowUp") onresize(shown - step);
    else if (event.key === "ArrowDown") onresize(shown + step);
    else if (event.key === "Home") onresize(0);
    else if (event.key === "End") onresize(fit);
    else return;
    event.preventDefault();
  }
</script>

<!-- A focusable separator is ARIA's window-splitter pattern; Svelte's lint does not know it. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  role="separator"
  aria-orientation="horizontal"
  aria-label={label}
  aria-valuenow={Math.round(shown)}
  aria-valuemin={140}
  aria-valuemax={Math.max(140, Math.round(fit))}
  tabindex="0"
  title="Drag to resize · double-click to fit"
  class="group/resize -mt-px flex h-3 cursor-row-resize touch-none items-center justify-center rounded-b-panel outline-none hover:bg-surface-2 focus-visible:bg-surface-2 {start ? 'bg-surface-2' : ''}"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  ondblclick={() => onresize(fit)}
  onkeydown={key}
>
  <GripHorizontal size={12} class="text-faint group-hover/resize:text-muted" />
</div>
