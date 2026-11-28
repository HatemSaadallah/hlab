<script lang="ts">
  // A single-line input; Enter submits.
  import type { HTMLInputAttributes } from "svelte/elements";

  type Props = Omit<HTMLInputAttributes, "value"> & { value: string; invalid?: boolean; mono?: boolean; onsubmit?: () => void };
  let { value = $bindable(), invalid = false, mono = false, onsubmit, class: extra = "", ...rest }: Props = $props();

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && onsubmit) {
      event.preventDefault();
      onsubmit();
    }
  }
</script>

<input
  bind:value
  {onkeydown}
  spellcheck="false"
  autocomplete="off"
  aria-invalid={invalid}
  class="h-8.5 w-full rounded-lg border bg-surface-2 px-3 text-[13px] transition-colors outline-none placeholder:text-faint focus:bg-surface {invalid
    ? 'border-danger/70 focus:border-danger'
    : 'border-line hover:border-line-strong focus:border-accent/70'} {mono ? 'font-mono text-[12.5px]' : ''} {extra}"
  {...rest}
/>
