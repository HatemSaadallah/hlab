<script lang="ts">
  // The workflow as a canvas: tiles over an SVG layer of arrows. Drag the background to
  // pan, drag a tile to move it (saved when dropped), click a tile to open its substep,
  // Ctrl+wheel to zoom.
  import { untrack } from "svelte";
  import type { GraphTile as Tile, WorkflowGraph } from "$lib/ipc/bindings";
  import { theme } from "$lib/shell/theme.svelte";
  import { canvasSize, dragTo, edgePath, isDrag, onScrollbar, tilePositions, type Point } from "./graph";
  import GraphTile from "./GraphTile.svelte";
  import { clickSelects, isSelected, openMenu, selection, setSelection } from "./selection.svelte";
  import { own } from "./own";
  import { majorColor } from "./substep";

  type Props = {
    graph: WorkflowGraph;
    zoom: number;
    onzoom: (zoom: number) => void;
    onselect: (tile: Tile) => void;
    onmove: (substepId: string, at: Point) => void;
    /** The most the view may take, in pixels; it never grows past the graph itself. */
    height: number;
  };
  let { graph, zoom, onzoom, onselect, onmove, height }: Props = $props();
  const uid = $props.id();

  type Drag = { id: string; startX: number; startY: number; from: Point; moving: boolean };
  type Pan = { startX: number; startY: number; left: number; top: number; moving: boolean };

  let viewport = $state<HTMLDivElement>();
  let moved = $state<Record<string, Point>>({});
  let drag = $state<Drag | null>(null);
  let pan = $state<Pan | null>(null);
  let hovered = $state<string | null>(null);
  let suppressClick = false;

  const positions = $derived(tilePositions(graph.tiles, moved));
  const tileSize = $derived({ width: graph.tileWidth, height: graph.tileHeight, padding: graph.padding });
  const size = $derived(canvasSize(graph, Object.values(positions), tileSize));
  const selectedId = $derived(graph.tiles.find((tile) => tile.selected)?.substepId);

  // Fresh positions from Rust replace local ones, except for a tile still in hand.
  $effect(() => {
    void graph;
    untrack(() => {
      const held = drag?.moving ? drag.id : undefined;
      const kept = held ? own(moved, held) : undefined;
      moved = held && kept ? { [held]: kept } : {};
    });
  });

  // Bring the selected substep into view when the selection changes, once the canvas
  // has its size.
  $effect(() => {
    const id = selectedId;
    if (!id || !viewport) return;
    const frame = requestAnimationFrame(() => untrack(() => reveal(id)));
    return () => cancelAnimationFrame(frame);
  });

  function reveal(id: string) {
    const at = positions[id];
    const view = viewport;
    if (!at || !view) return;
    const left = at.x * zoom;
    const top = at.y * zoom;
    const width = graph.tileWidth * zoom;
    const height = graph.tileHeight * zoom;
    const inside =
      left >= view.scrollLeft &&
      left + width <= view.scrollLeft + view.clientWidth &&
      top >= view.scrollTop &&
      top + height <= view.scrollTop + view.clientHeight;
    if (inside) return;
    view.scrollTo({ left: left + width / 2 - view.clientWidth / 2, top: top + height / 2 - view.clientHeight / 2, behavior: "smooth" });
  }

  // Ctrl+wheel zooms; it needs a listener that may cancel the page's own zoom.
  $effect(() => {
    const element = viewport;
    if (!element) return;
    const onwheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return;
      event.preventDefault();
      onzoom(zoom * (event.deltaY < 0 ? 1.1 : 1 / 1.1));
    };
    element.addEventListener("wheel", onwheel, { passive: false });
    return () => element.removeEventListener("wheel", onwheel);
  });

  /** A Shift-drag selection box, in graph coordinates. */
  let box = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);

  function graphPoint(event: PointerEvent): { x: number; y: number } {
    const rect = viewport!.getBoundingClientRect();
    return {
      x: (event.clientX - rect.left + viewport!.scrollLeft) / zoom,
      y: (event.clientY - rect.top + viewport!.scrollTop) / zoom,
    };
  }

  function startPan(event: PointerEvent) {
    if (event.button !== 0 || !viewport) return;
    if (event.target === viewport && onScrollbar(event.offsetX, event.offsetY, viewport.clientWidth, viewport.clientHeight)) return;
    if (event.shiftKey) {
      const at = graphPoint(event);
      box = { x0: at.x, y0: at.y, x1: at.x, y1: at.y };
      viewport.setPointerCapture?.(event.pointerId);
      return;
    }
    suppressClick = false;
    pan = { startX: event.clientX, startY: event.clientY, left: viewport.scrollLeft, top: viewport.scrollTop, moving: false };
    // Keep the release even when it happens outside the window.
    viewport.setPointerCapture?.(event.pointerId);
  }

  function startDrag(event: PointerEvent, tile: Tile) {
    event.stopPropagation();
    if (event.button !== 0) return;
    suppressClick = false;
    pan = null;
    (event.currentTarget as Element | null)?.setPointerCapture?.(event.pointerId);
    drag = { id: tile.substepId, startX: event.clientX, startY: event.clientY, from: positions[tile.substepId] ?? { x: tile.x, y: tile.y }, moving: false };
  }

  function onpointermove(event: PointerEvent) {
    if (box && viewport) {
      const at = graphPoint(event);
      box = { ...box, x1: at.x, y1: at.y };
      return;
    }
    const held = drag ?? pan;
    if (!held) return;
    const dx = event.clientX - held.startX;
    const dy = event.clientY - held.startY;
    if (!held.moving && isDrag(dx, dy)) held.moving = true;
    if (!held.moving) return;
    if (drag) {
      moved[drag.id] = dragTo(drag.from, dx, dy, zoom, graph.padding);
    } else if (pan && viewport) {
      viewport.scrollLeft = pan.left - dx;
      viewport.scrollTop = pan.top - dy;
    }
  }

  function onpointerup() {
    if (box) {
      const [left, right] = [Math.min(box.x0, box.x1), Math.max(box.x0, box.x1)];
      const [top, bottom] = [Math.min(box.y0, box.y1), Math.max(box.y0, box.y1)];
      const covered = graph.tiles.filter((tile) => {
        const at = positions[tile.substepId] ?? { x: tile.x, y: tile.y };
        return at.x < right && at.x + graph.tileWidth > left && at.y < bottom && at.y + graph.tileHeight > top;
      });
      const ids = covered.flatMap((tile) => (tile.cardId ? [tile.cardId] : []));
      if (right - left > 4 || bottom - top > 4) setSelection([...selection.ids, ...ids]);
      box = null;
      return;
    }
    const dropped = drag?.moving ? own(moved, drag.id) : undefined;
    if (drag && dropped) {
      suppressClick = true;
      onmove(drag.id, dropped);
    }
    drag = null;
    pan = null;
  }

  function click(tile: Tile, event: MouseEvent) {
    if (suppressClick) {
      suppressClick = false;
      return;
    }
    if (tile.cardId && !clickSelects(event, tile.cardId, selection.order)) return;
    onselect(tile);
  }

  function edgeLook(edge: { from: string; to: string; live: boolean }): string {
    if (hovered && (edge.from === hovered || edge.to === hovered)) return "stroke-text/70";
    return edge.live ? "stroke-accent/80" : "stroke-line-strong";
  }
</script>

<svelte:window {onpointermove} {onpointerup} onpointercancel={onpointerup} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={viewport}
  style:height="{Math.min(height, size.height * zoom + 2)}px"
  class="overflow-auto rounded-panel border border-line bg-bg {pan?.moving || drag?.moving ? 'cursor-grabbing' : 'cursor-grab'}"
  onpointerdown={startPan}
>
  <div class="relative" style:width="{size.width * zoom}px" style:height="{size.height * zoom}px">
    <div
      class="dots absolute top-0 left-0 origin-top-left"
      style:width="{size.width}px"
      style:height="{size.height}px"
      style:transform="scale({zoom})"
    >
      <svg class="pointer-events-none absolute inset-0" width={size.width} height={size.height} aria-hidden="true">
        <defs>
          <marker id="{uid}-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
            <path d="M 0 1 L 9 5 L 0 9 z" class="fill-line-strong" />
          </marker>
          <marker id="{uid}-arrow-live" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
            <path d="M 0 1 L 9 5 L 0 9 z" class="fill-accent" />
          </marker>
        </defs>
        {#each graph.edges as edge (`${edge.from}>${edge.to}`)}
          {@const from = positions[edge.from]}
          {@const to = positions[edge.to]}
          {#if from && to}
            {@const path = edgePath(from, to, graph.tileWidth, graph.tileHeight)}
            <path d={path} fill="none" stroke-width="1.6" class="transition-[stroke] duration-200 {edgeLook(edge)}" marker-end="url(#{uid}-{edge.live ? 'arrow-live' : 'arrow'})" />
            {#if edge.live}
              <path d={path} fill="none" stroke-width="2" stroke-linecap="round" stroke-dasharray="2 12" class="flow stroke-accent" />
            {/if}
          {/if}
        {/each}
      </svg>
      {#each graph.tiles as tile (tile.substepId)}
        <GraphTile
          {tile}
          at={positions[tile.substepId] ?? { x: tile.x, y: tile.y }}
          width={graph.tileWidth}
          height={graph.tileHeight}
          color={majorColor(tile.major, theme.current)}
          dragging={drag?.moving === true && drag.id === tile.substepId}
          onpointerdown={(event) => startDrag(event, tile)}
          onclick={(event) => click(tile, event)}
          oncontextmenu={(event) => tile.cardId && openMenu(event, tile.cardId)}
          checked={tile.cardId !== null && isSelected(tile.cardId)}
          onhover={(on) => (hovered = on ? tile.substepId : hovered === tile.substepId ? null : hovered)}
        />
      {/each}
      {#if box}
        <div
          class="pointer-events-none absolute rounded-md border border-dashed border-accent bg-accent/8"
          style:left="{Math.min(box.x0, box.x1)}px"
          style:top="{Math.min(box.y0, box.y1)}px"
          style:width="{Math.abs(box.x1 - box.x0)}px"
          style:height="{Math.abs(box.y1 - box.y0)}px"
        ></div>
      {/if}
    </div>
  </div>
</div>

<style>
  .dots {
    background-image: radial-gradient(circle, var(--rl-line) 1px, transparent 1.4px);
    background-size: 22px 22px;
  }

  /* Dots travel along live arrows towards the work they lead to. */
  /* Stepped like the other endless indicators: each frame is a repaint. */
  .flow {
    animation: flow 1.1s steps(7, end) infinite;
  }

  @keyframes flow {
    to {
      stroke-dashoffset: -14;
    }
  }
</style>
