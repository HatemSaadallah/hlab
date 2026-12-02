<script lang="ts">
  // A vertical divider beside a side column: drag it left or right to change the
  // column's width, use the arrow keys (Shift for bigger steps), or double-click to
  // reset to the default width.
  type Props = {
    side: "left" | "right";
    label: string;
    value: number;
    min: number;
    max: number;
    resetTo: number;
    onresize: (width: number) => void;
  };
  let { side, label, value, min, max, resetTo, onresize }: Props = $props();

  let start: { x: number; width: number } | null = $state(null);

  function down(event: PointerEvent) {
    if (event.button !== 0) return;
    start = { x: event.clientX, width: value };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    event.preventDefault();
  }

  function move(event: PointerEvent) {
    if (!start) return;
    const delta = event.clientX - start.x;
    onresize(start.width + (side === "left" ? delta : -delta));
  }

  function up() {
    start = null;
  }

  function key(event: KeyboardEvent) {
    const step = event.shiftKey ? 80 : 20;
    const grow = side === "left" ? "ArrowRight" : "ArrowLeft";
    const shrink = side === "left" ? "ArrowLeft" : "ArrowRight";
    if (event.key === grow) onresize(value + step);
    else if (event.key === shrink) onresize(value - step);
    else if (event.key === "Home") onresize(min);
    else if (event.key === "End") onresize(max);
    else return;
    event.preventDefault();
  }
</script>

<!-- A focusable separator is ARIA's window-splitter pattern; Svelte's lint does not know it. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  role="separator"
  aria-orientation="vertical"
  aria-label={label}
  aria-valuenow={Math.round(value)}
  aria-valuemin={min}
  aria-valuemax={Math.max(min, Math.round(max))}
  tabindex="0"
  title="Drag to resize · double-click to reset"
  class="group/pane relative z-20 -mx-1 flex w-2 shrink-0 cursor-col-resize touch-none select-none items-center justify-center outline-none"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  ondblclick={() => onresize(resetTo)}
  onkeydown={key}
>
  <span
    class="pointer-events-none h-full w-0.5 transition-colors {start
      ? 'bg-accent'
      : 'bg-transparent group-hover/pane:bg-accent/70 group-focus-visible/pane:bg-accent'}"
    aria-hidden="true"
  ></span>
</div>
