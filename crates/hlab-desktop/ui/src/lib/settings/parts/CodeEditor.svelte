<script lang="ts">
  // A whole file as text, with line numbers; the line a problem is on is marked.
  // Ctrl+Enter saves.
  type Props = {
    value: string;
    label: string;
    rows?: number;
    problemLine?: number | null;
    invalid?: boolean;
    placeholder?: string;
    readonly?: boolean;
    onsubmit?: () => void;
  };
  let { value = $bindable(), label, rows = 14, problemLine = null, invalid = false, placeholder, readonly = false, onsubmit }: Props = $props();

  let scrollTop = $state(0);
  const lines = $derived(Math.max(1, value.split("\n").length));

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey) && onsubmit) {
      event.preventDefault();
      onsubmit();
    }
  }
</script>

<div
  class="relative flex overflow-hidden rounded-lg border bg-bg font-mono text-[12.5px] leading-5 transition-colors {invalid
    ? 'border-danger/60'
    : 'border-line focus-within:border-accent/60'}"
  style:height="{rows * 20 + 20}px"
>
  <div class="w-11 shrink-0 overflow-hidden border-r border-line bg-surface-2/50 py-2.5 text-right text-faint select-none" aria-hidden="true">
    <div style:transform="translateY({-scrollTop}px)">
      {#each { length: lines } as _, index (index)}
        <div class="pr-2.5 tabular-nums {problemLine === index + 1 ? 'bg-danger/20 font-semibold text-danger' : ''}">{index + 1}</div>
      {/each}
    </div>
  </div>
  <textarea
    bind:value
    {onkeydown}
    onscroll={(event) => (scrollTop = event.currentTarget.scrollTop)}
    aria-label={label}
    aria-invalid={invalid}
    {placeholder}
    {readonly}
    wrap="off"
    spellcheck="false"
    autocomplete="off"
    class="min-w-0 flex-1 resize-none bg-transparent px-3 py-2.5 text-text outline-none placeholder:text-faint"
  ></textarea>
</div>
