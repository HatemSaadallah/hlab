<script lang="ts">
  // A footer chip that opens its popover above it. The popover is anchored to the chip
  // itself, so it stays in place however the footer is laid out, flips or shifts to stay
  // inside the window, closes with Escape or a click outside, and gives focus back.
  import { X } from "@lucide/svelte";
  import { Popover } from "bits-ui";
  import type { Snippet } from "svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { toneSoft, type Tone } from "$lib/ui/tone";

  type Props = {
    /** The chip's own name: "Work", "Lead", … */
    name: string;
    value: string;
    tone: Tone;
    /** Shown after the value on wide windows; always in the hover text. */
    detail?: string | null;
    /** Show the detail on narrow windows too (it is short and matters). */
    detailAlways?: boolean;
    /** Tints the whole chip, for an ETA that needs the researcher. */
    highlight?: boolean;
    pulse?: boolean;
    title: string;
    subtitle?: string;
    width?: string;
    icon?: Snippet;
    children: Snippet;
  };
  let { name, value, tone, detail, detailAlways = false, highlight = false, pulse = false, title, subtitle, width = "w-[420px]", icon, children }: Props =
    $props();

  let open = $state(false);
  const hover = $derived([`${name}: ${value}`, detail].filter(Boolean).join(" · "));
</script>

<Popover.Root bind:open>
  <Popover.Trigger
    class="group flex h-6 min-w-0 shrink items-center gap-1.5 rounded-md px-2 text-[12px] transition-colors data-[state=open]:bg-surface-3 {highlight
      ? `${toneSoft[tone]} hover:brightness-110`
      : 'hover:bg-surface-2'}"
    title={hover}
    aria-label="{name}: {value}. Open {title}"
  >
    {#if icon}{@render icon()}{:else}<StatusDot {tone} {pulse} />{/if}
    <span class="shrink-0 {highlight ? '' : 'text-muted'}">{name}</span>
    <span class="min-w-0 truncate font-medium tabular-nums {highlight ? '' : 'text-text'}">{value}</span>
    {#if detail}
      <span class="min-w-0 truncate {highlight ? 'opacity-80' : 'text-faint'} {detailAlways ? 'hidden shrink-0 min-[1080px]:inline' : 'hidden min-[1640px]:inline'}">· {detail}</span>
    {/if}
  </Popover.Trigger>
  <Popover.Portal>
    <Popover.Content
      side="top"
      align="start"
      sideOffset={8}
      collisionPadding={12}
      class="footer-menu z-50 flex max-h-[min(720px,calc(var(--bits-floating-available-height)-4px))] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-panel border border-line-strong bg-surface shadow-panel outline-none {width}"
    >
      <header class="flex shrink-0 items-start gap-3 border-b border-line px-4 pt-3 pb-2.5">
        <div class="min-w-0 flex-1">
          <h3 class="text-[13.5px] font-semibold">{title}</h3>
          {#if subtitle}<p class="truncate text-[12px] text-muted" title={subtitle}>{subtitle}</p>{/if}
        </div>
        <Popover.Close class="-mr-1.5 grid size-7 shrink-0 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text" aria-label="Close">
          <X size={15} />
        </Popover.Close>
      </header>
      <div class="min-h-0 flex-1 overflow-y-auto">
        {@render children()}
      </div>
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>

<style>
  :global(.footer-menu) {
    transform-origin: var(--bits-floating-transform-origin);
    animation: footer-menu-in 140ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  @keyframes -global-footer-menu-in {
    from {
      opacity: 0;
      transform: translateY(4px) scale(0.98);
    }
  }
</style>
