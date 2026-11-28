<script lang="ts">
  // The top of a detail: what it is, when it was last read, and Refresh.
  import { RefreshCw } from "@lucide/svelte";
  import type { Component, Snippet } from "svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import { clock } from "./clock.svelte";
  import { ago, exact } from "./format";

  type Props = {
    icon: Component;
    title: string;
    badge?: string;
    meta?: Snippet;
    checkedAt: number | null;
    reading: boolean;
    onrefresh: () => void;
    actions?: Snippet;
  };
  let { icon: Icon, title, badge, meta, checkedAt, reading, onrefresh, actions }: Props = $props();
</script>

<header class="flex flex-wrap items-start justify-between gap-x-4 gap-y-2.5">
  <div class="flex min-w-[240px] flex-1 items-start gap-3">
    <span class="grid size-10 shrink-0 place-items-center rounded-xl bg-accent/12 text-accent"><Icon size={19} /></span>
    <div class="min-w-0 flex-1">
      <div class="flex flex-wrap items-center gap-2">
        <h2 class="truncate text-[17px] font-semibold tracking-tight" {title}>{title}</h2>
        {#if badge}<Badge tone="info">{badge}</Badge>{/if}
      </div>
      <p class="mt-0.5 flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-[12px] text-muted">
        {@render meta?.()}
        {#if reading}
          <span class="whitespace-nowrap text-info">Reading…</span>
        {:else if checkedAt}
          <span class="whitespace-nowrap" title={exact(checkedAt)}>checked {ago(checkedAt, clock.now)}</span>
        {/if}
      </p>
    </div>
  </div>
  <div class="flex shrink-0 items-center gap-1.5">
    {@render actions?.()}
    <Button size="sm" variant="primary" onclick={onrefresh} disabled={reading} aria-label="Refresh {title}">
      <RefreshCw size={13} class={reading ? "animate-spin" : ""} /> Refresh
    </Button>
  </div>
</header>
