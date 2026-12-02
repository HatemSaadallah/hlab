<script lang="ts">
  // An agent's question: its options, a free answer and files to go with it. Click picks
  // an option, a double click answers with it, Enter answers (with the focused option when
  // on one), arrow keys move between options, and Escape hands back to the caller (Later
  // in the pop-up). Typed text wins over a picked option. Enter on a button presses it.
  import { Check, Paperclip } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import type { ChatAttachment, QuestionView } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import AttachmentChips from "./AttachmentChips.svelte";
  import { pickMore } from "./attachments";

  type Props = {
    question: QuestionView;
    /** Returns the error to show, if answering failed. */
    onanswer: (typed: string, selected: string | null, attachments: string[]) => Promise<string | undefined>;
    onescape?: () => void;
    hint?: string;
    secondary?: Snippet;
    large?: boolean;
  };
  let { question, onanswer, onescape, hint, secondary, large = false }: Props = $props();

  let selected = $state<string | null>(null);
  let typed = $state("");
  let attachments = $state<ChatAttachment[]>([]);
  let busy = $state(false);
  let error = $state<string>();
  let options: HTMLDivElement | undefined = $state();

  async function answer(withOption = selected) {
    if (busy) return;
    busy = true;
    error = await onanswer(
      typed,
      withOption,
      attachments.map((file) => file.path),
    );
    busy = false;
    if (!error) {
      typed = "";
      selected = null;
      attachments = [];
    }
  }

  async function attach() {
    error = undefined;
    const picked = await pickMore(attachments);
    if (Array.isArray(picked)) attachments = picked;
    else error = picked.error;
  }

  function radios(): HTMLElement[] {
    return options ? Array.from(options.querySelectorAll<HTMLElement>("[role=radio]")) : [];
  }

  function move(step: number) {
    const labels = question.options.map((option) => option.label);
    if (labels.length === 0) return;
    const all = radios();
    const focused = document.activeElement instanceof HTMLElement ? all.indexOf(document.activeElement) : -1;
    const current = focused >= 0 ? focused : selected ? labels.indexOf(selected) : -1;
    const base = current >= 0 ? current : step > 0 ? -1 : 0;
    const next = (base + step + labels.length) % labels.length;
    selected = labels[next] ?? null;
    all[next]?.focus();
  }

  /** The option a focused radio stands for. */
  function optionAt(target: HTMLElement): string | null {
    const index = radios().indexOf(target);
    return index >= 0 ? (question.options[index]?.label ?? null) : null;
  }

  function onkeydown(event: KeyboardEvent) {
    const target = event.target instanceof HTMLElement ? event.target : null;
    const onOption = target?.getAttribute("role") === "radio";
    if (event.key === "Escape" && onescape) {
      event.preventDefault();
      event.stopPropagation();
      onescape();
    } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      // Skip, Later and the file buttons do what they say.
      if (target instanceof HTMLButtonElement) return;
      event.preventDefault();
      void answer(onOption && target ? optionAt(target) : selected);
    } else if (onOption) {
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
      {#each question.options as option, index (index)}
        {@const picked = selected === option.label}
        <div
          role="radio"
          tabindex={picked || (!selected && index === 0) ? 0 : -1}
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
  <div class="flex items-center gap-1.5">
    <input
      bind:value={typed}
      placeholder={question.options.length > 0 ? "Or write your own answer…" : "Your answer…"}
      aria-label="Your answer"
      class="h-9 min-w-0 flex-1 rounded-lg border border-line bg-surface-2 px-3 text-[13px] outline-none placeholder:text-faint focus:border-accent/60"
    />
    <button
      type="button"
      class="grid size-9 shrink-0 place-items-center rounded-lg text-muted hover:bg-surface-2 hover:text-text"
      aria-label="Attach files"
      title="Attach files"
      onclick={attach}
    >
      <Paperclip size={15} />
    </button>
  </div>
  {#if attachments.length > 0}
    <AttachmentChips files={attachments} onremove={(path) => (attachments = attachments.filter((other) => other.path !== path))} />
  {/if}
  {#if error}<p role="alert" class="text-[12px] text-danger">{error}</p>{/if}
  <div class="flex items-center gap-2">
    <p class="min-w-0 flex-1 text-[12px] text-faint">{hint ?? "Double-click an option to answer with it."}</p>
    {@render secondary?.()}
    <Button variant="primary" size="sm" {busy} onclick={() => answer()}>Answer</Button>
  </div>
</div>
