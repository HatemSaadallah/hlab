<script lang="ts">
  // One timeline line: time, an icon in the event's tone, the title and a short detail.
  // Opening it shows the burst's files or commands, or the facts behind the event.
  import { ChevronRight } from "@lucide/svelte";
  import OpenFileButton from "$lib/files/OpenFileButton.svelte";
  import { openFile, openers } from "$lib/files/openers.svelte";
  import type { EventLine } from "$lib/ipc/bindings";
  import { toneSoft, toneText } from "$lib/ui/tone";
  import { clock, exact, iso, span } from "./format";
  import { eventIcon } from "./look";

  let { line, open, ontoggle }: { line: EventLine; open: boolean; ontoggle: () => void } = $props();

  const Icon = $derived(eventIcon[line.kind]);
  const expandable = $derived(line.items.length > 0 || line.facts.length > 0);
</script>

<li class="group relative">
  <span class="absolute top-0 bottom-0 left-[75.5px] w-px bg-line group-first:top-5 group-last:bottom-auto group-last:h-5 group-only:hidden" aria-hidden="true"></span>
  <button
    type="button"
    data-row
    class="relative grid w-full grid-cols-[44px_28px_minmax(0,1fr)_16px] items-start gap-x-2.5 rounded-lg px-2 py-1.5 text-left transition-colors {open ? 'bg-surface-2' : 'hover:bg-surface-2/70'}"
    aria-expanded={expandable ? open : undefined}
    onclick={ontoggle}
    ondblclick={() => line.file && void openFile(line.file, openers.value?.preferred ?? "default-app")}
  >
    <time class="pt-[5px] text-right text-[12px] text-faint tabular-nums" title={exact(line.at)} datetime={iso(line.at)}>{clock(line.at)}</time>
    <span class="relative z-10 grid size-7 place-items-center rounded-full ring-4 ring-bg {toneSoft[line.tone]}"><Icon size={14} /></span>
    <span class="min-w-0 pt-[3px]">
      <span class="line-clamp-2 text-[13px] leading-snug {line.tone === 'danger' ? 'text-danger' : 'text-text'}" title={line.title}>{line.title}</span>
      {#if line.detail}
        <span class="mt-0.5 block truncate text-[12px] text-muted {line.detailMono ? 'font-mono text-[11.5px]' : ''}" title={line.detail}>{line.detail}</span>
      {/if}
    </span>
    {#if expandable}
      <ChevronRight size={14} class="mt-[7px] text-faint transition-transform duration-150 {open ? 'rotate-90' : ''}" />
    {/if}
  </button>

  {#if line.file}
    <span class="absolute top-1.5 right-8 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100 has-[[data-state=open]]:opacity-100">
      <OpenFileButton path={line.file} />
    </span>
  {/if}

  {#if open && expandable}
    <div class="relative mt-1 mb-2 ml-[100px] mr-2 rounded-lg border border-line bg-surface p-3 text-[12.5px]">
      {#if line.items.length > 0}
        {#if line.from !== null && line.at !== null}
          <p class="mb-2 text-[12px] text-muted">{clock(line.from)} – {clock(line.at)} · over {span(line.at - line.from)}</p>
        {/if}
        <ol class="selectable max-h-72 space-y-0.5 overflow-y-auto">
          {#each line.items as item, index (index)}
            <li class="grid grid-cols-[40px_minmax(0,1fr)] gap-2">
              <time class="text-[11.5px] text-faint tabular-nums" title={exact(item.at)}>{clock(item.at)}</time>
              <span class="flex min-w-0 items-start gap-2">
                <span class="min-w-0 flex-1 font-mono text-[11.5px] [overflow-wrap:anywhere] text-text/90" title={item.hint ?? undefined}>{item.text}</span>
                {#if item.file}<OpenFileButton path={item.file} small />{/if}
              </span>
            </li>
          {/each}
        </ol>
      {:else}
        <dl class="selectable grid grid-cols-[minmax(84px,auto)_minmax(0,1fr)] gap-x-4 gap-y-1.5">
          {#each line.facts as fact, index (index)}
            <dt class="text-[12px] {fact.tone ? toneText[fact.tone] : 'text-muted'}">{fact.label}</dt>
            <dd class="min-w-0 break-words whitespace-pre-wrap {fact.mono ? 'font-mono text-[11.5px] text-text/90' : 'text-text'}">{fact.value}</dd>
          {/each}
        </dl>
      {/if}
    </div>
  {/if}
</li>
