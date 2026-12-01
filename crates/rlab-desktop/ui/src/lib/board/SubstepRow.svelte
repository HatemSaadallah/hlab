<script lang="ts">
  // One substep on the board: its state symbol, title, what its agent is doing, and the
  // backend when it is not the project's default.
  import type { BoardSubstep } from "$lib/ipc/bindings";
  import Spinner from "$lib/ui/Spinner.svelte";
  import { toneText } from "$lib/ui/tone";
  import { etaSentence, etaShort } from "./eta";
  import { clickSelects, isSelected, openMenu, selection } from "./selection.svelte";
  import { substepLook } from "./substep";

  type Props = { row: BoardSubstep; selected: boolean; onselect: (cardId: string) => void };
  let { row, selected, onselect }: Props = $props();
  const look = $derived(substepLook[row.status]);
  const eta = $derived(etaShort(row.eta));
  const checked = $derived(isSelected(row.cardId));
</script>

<button
  type="button"
  data-card={row.cardId}
  aria-current={selected ? "true" : undefined}
  aria-pressed={checked ? "true" : undefined}
  class="group relative flex w-full items-start gap-2.5 rounded-lg py-2 pr-2.5 pl-3 text-left transition-colors duration-150 {checked
    ? 'bg-accent/12 ring-1 ring-accent/50'
    : selected
      ? 'bg-surface-3'
      : 'hover:bg-surface-2'}"
  onclick={(event) => clickSelects(event, row.cardId, selection.order) && onselect(row.cardId)}
  oncontextmenu={(event) => openMenu(event, row.cardId)}
>
  {#if selected}<span class="absolute inset-y-2 left-0 w-0.5 rounded-full bg-accent"></span>{/if}
  <span class="mt-[3px] grid size-3.5 shrink-0 place-items-center {toneText[look.tone]}">
    {#if look.working}<Spinner size={12} />{:else}<look.icon size={14} strokeWidth={2.25} />{/if}
  </span>
  <span class="min-w-0 flex-1">
    <span class="flex items-center gap-2">
      <span class="min-w-0 flex-1 truncate text-[13px] font-medium {row.status === 'abandoned' ? 'text-muted line-through' : ''}" title={row.title}>
        {row.title}
      </span>
      {#if row.backend}
        <span class="shrink-0 rounded border border-line-strong px-1.5 text-[10.5px] leading-4 font-medium text-muted" title="Runs on {row.backend}">
          {row.backend}
        </span>
      {/if}
    </span>
    <span class="mt-0.5 flex min-w-0 items-center gap-1 text-[11.5px]">
      <span class="shrink-0 {toneText[look.tone]}">{row.statusLabel}</span>
      {#if row.activity}
        <span class="truncate text-muted" title={row.activity}>· {row.activity}</span>
      {/if}
      {#if eta && row.eta}
        <span class="ml-auto shrink-0 pl-1 tabular-nums {row.eta.overdue ? 'text-warning' : 'text-faint'}" title={etaSentence(row.eta)}>{eta}</span>
      {:else if row.tokens}
        <span class="ml-auto shrink-0 pl-1 text-[11px] text-faint tabular-nums" title="{row.tokens.label} tokens ({row.tokens.detail})">{row.tokens.label} tok</span>
      {/if}
    </span>
  </span>
</button>
