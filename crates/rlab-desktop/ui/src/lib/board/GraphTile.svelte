<script lang="ts">
  // One substep on the graph: its major step's colour stripe, title and status.
  import type { GraphTile } from "$lib/ipc/bindings";
  import type { Point } from "./graph";
  import { etaSentence, etaShort } from "./eta";
  import StatePill from "./StatePill.svelte";
  import { substepLook, toneBorder } from "./substep";

  type Props = {
    tile: GraphTile;
    at: Point;
    width: number;
    height: number;
    color: string;
    dragging: boolean;
    onpointerdown: (event: PointerEvent) => void;
    onclick: (event: MouseEvent) => void;
    oncontextmenu: (event: MouseEvent) => void;
    onhover: (hovered: boolean) => void;
    /** One of several substeps selected together (Ctrl-click, Shift-drag). */
    checked: boolean;
  };
  let { tile, at, width, height, color, dragging, onpointerdown, onclick, oncontextmenu, onhover, checked }: Props = $props();

  const look = $derived(tile.status ? substepLook[tile.status] : undefined);
  const border = $derived(tile.selected || checked ? "border-accent" : look ? toneBorder[look.tone] : "border-line-strong");
  const motion = $derived(
    dragging
      ? "z-20 scale-[1.03] cursor-grabbing shadow-xl"
      : "cursor-grab transition-[left,top,transform,box-shadow,border-color] duration-300 ease-out hover:-translate-y-0.5 hover:shadow-lg",
  );
</script>

<button
  type="button"
  data-substep={tile.substepId}
  aria-label={tile.statusLabel ? `${tile.title}: ${tile.statusLabel}` : tile.title}
  aria-current={tile.selected ? "true" : undefined}
  title={tile.title}
  class="absolute flex overflow-hidden rounded-xl border bg-surface text-left shadow-panel {border} {motion} {tile.selected
    ? 'ring-[3px] ring-accent/25'
    : ''} {checked ? 'ring-2 ring-accent/60' : ''} {look?.working ? 'working' : ''}"
  style:left="{at.x}px"
  style:top="{at.y}px"
  style:width="{width}px"
  style:height="{height}px"
  {onpointerdown}
  {onclick}
  {oncontextmenu}
  aria-pressed={checked ? "true" : undefined}
  onpointerenter={() => onhover(true)}
  onpointerleave={() => onhover(false)}
>
  <span class="w-1.5 shrink-0" style:background={color}></span>
  <span class="flex min-w-0 flex-1 flex-col justify-between gap-1 px-3 py-2.5">
    <span class="line-clamp-2 text-[12.5px] leading-snug font-semibold">{tile.title}</span>
    {#if tile.status && tile.statusLabel}
      <span class="flex min-w-0 items-center gap-1.5">
        <StatePill status={tile.status} label={tile.statusLabel} small />
        {#if tile.eta && etaShort(tile.eta)}
          <span class="truncate text-[10.5px] tabular-nums {tile.eta.overdue ? 'text-warning' : 'text-faint'}" title={etaSentence(tile.eta)}>{etaShort(tile.eta)}</span>
        {/if}
      </span>
    {/if}
  </span>
</button>

<style>
  /*
   * A working tile breathes softly, so live work is easy to find in a large graph. The
   * glow is a ring whose opacity changes in a few steps: animating the shadow itself
   * repainted the tile on every frame. The button is already `position: absolute`, so it
   * must not switch to `position: relative` (which would shift later working tiles down
   * in flow, out of alignment with their SVG arrows).
   */
  .working::after {
    content: "";
    position: absolute;
    inset: -4px;
    border-radius: inherit;
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--rl-agent) 22%, transparent);
    opacity: 0;
    pointer-events: none;
    animation: breathe 2.4s steps(6, jump-none) infinite;
  }

  @keyframes breathe {
    50% {
      opacity: 1;
    }
  }
</style>
