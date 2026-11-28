<script lang="ts">
  // An agent's question: its options and a free answer. Click picks an option, a double
  // click answers with it, Enter answers, arrow keys move between options, and Escape
  // hands back to the caller (Later in the pop-up). Typed text wins over a picked option.
  import { Check } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import type { QuestionView } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";

  type Props = {
    question: QuestionView;
    /** Returns the error to show, if answering failed. */
    onanswer: (typed: string, selected: string | null) => Promise<string | undefined>;
    onescape?: () => void;
    hint?: string;
    secondary?: Snippet;
    large?: boolean;
  };
  let { question, onanswer, onescape, hint, secondary, large = false }: Props = $props();

  let selected = $state<string | null>(null);
  let typed = $state("");
  let busy = $state(false);
  let error = $state<string>();
  let options: HTMLDivElement | undefined = $state();

  async function answer(withOption = selected) {
    if (busy) return;
    busy = true;
    error = await onanswer(typed, withOption);
    busy = false;
    if (!error) {
      typed = "";
      selected = null;
    }
  }

  function move(step: number) {
    const labels = question.options.map((option) => option.label);
    if (labels.length === 0) return;
    const radios = options ? Array.from(options.querySelectorAll<HTMLElement>("[role=radio]")) : [];
    const focused = document.activeElement instanceof HTMLElement ? radios.indexOf(document.activeElement) : -1;
    const current = selected ? labels.indexOf(selected) : focused;
    const base = current >= 0 ? current : step > 0 ? -1 : 0;
    const next = (base + step + labels.length) % labels.length;
    selected = labels[next] ?? null;
    radios[next]?.focus();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && onescape) {
      event.preventDefault();
      event.stopPropagation();
      onescape();
    } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void answer();
    } else if (event.target instanceof HTMLElement && event.target.getAttribute("role") === "radio") {
      if (event.key === "ArrowDown" || event.key === "ArrowRight") {
        event.preventDefault();
        move(1);
      } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
        event.preventDefault();
        move(-1);
      }
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="space-y-3" {onkeydown}>
  {#if question.options.length > 0}
    <div bind:this={options} role="radiogroup" aria-label="Options" class="space-y-1.5">
      {#each question.options as option (option.label)}
        {@const picked = selected === option.label}
        <div
          role="radio"
          tabindex={picked || (!selected && option === question.options[0]) ? 0 : -1}
          aria-checked={picked}
          class="flex cursor-pointer items-start gap-3 rounded-lg border px-3.5 py-2.5 transition-[border-color,background] duration-150 {picked
            ? 'border-accent/70 bg-accent/10'
            : 'border-line bg-surface-2 hover:border-line-strong'}"
          onclick={() => (selected = option.label)}
          onkeydown={(event) => {
            if (event.key !== " ") return;
            event.preventDefault();
            selected = option.label;
          }}
          ondblclick={() => answer(option.label)}
        >
          <span class="mt-0.5 grid size-4 shrink-0 place-items-center rounded-full border {picked ? 'border-accent bg-accent text-accent-fg' : 'border-line-strong'}">
            {#if picked}<Check size={11} strokeWidth={3} />{/if}
          </span>
          <span class="min-w-0 flex-1">
            <span class="flex flex-wrap items-center gap-2">
              <span class="font-medium {large ? 'text-[13.5px]' : 'text-[13px]'}">{option.shown}</span>
              {#if option.recommended}
                <span class="rounded-full bg-accent/15 px-1.5 py-px text-[11px] font-medium text-accent">Recommended</span>
              {/if}
            </span>
            {#if option.description}<span class="mt-0.5 block text-[12.5px] text-muted">{option.description}</span>{/if}
          </span>
        </div>
      {/each}
    </div>
  {/if}
  <input
    bind:value={typed}
    placeholder={question.options.length > 0 ? "Or write your own answer…" : "Your answer…"}
    aria-label="Your answer"
    class="h-9 w-full rounded-lg border border-line bg-surface-2 px-3 text-[13px] outline-none placeholder:text-faint focus:border-accent/60"
  />
  {#if error}<p role="alert" class="text-[12px] text-danger">{error}</p>{/if}
  <div class="flex items-center gap-2">
    <p class="min-w-0 flex-1 text-[12px] text-faint">{hint ?? "Double-click an option to answer with it."}</p>
    {@render secondary?.()}
    <Button variant="primary" size="sm" {busy} onclick={() => answer()}>Answer</Button>
  </div>
</div>
