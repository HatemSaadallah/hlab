<script lang="ts" generics="Id extends string">
  // One choice out of a few: a segmented row, or a list whose items carry a hint. Arrow
  // keys move between items and Enter or Space picks one, so moving focus never saves.
  import { Check } from "@lucide/svelte";
  import { ToggleGroup } from "bits-ui";

  type Option = { id: Id; label: string; hint?: string };
  type Props = {
    options: Option[];
    value: Id | null;
    label: string;
    onpick: (id: Id) => void;
    layout?: "row" | "list";
    disabled?: boolean;
  };
  let { options, value, label, onpick, layout = "row", disabled = false }: Props = $props();

  // ToggleGroup uses "" for nothing selected; prefix ids so a blank id (e.g. "Same as work")
  // stays selectable and distinct from toggling the current choice off.
  const encode = (id: Id | null) => (id === null ? "" : `v:${id}`);

  function pick(next: string) {
    // A single toggle group lets the chosen item be pressed off; the choice stays.
    if (!next.startsWith("v:")) return;
    const id = next.slice(2) as Id;
    if (id === value) return;
    onpick(id);
  }
</script>

<!-- Bound through a getter, so the group always shows `value`: a pick that is cancelled or
     refused leaves the current choice checked. -->
<ToggleGroup.Root
  type="single"
  bind:value={() => encode(value), pick}
  aria-label={label}
  {disabled}
  class={layout === "row"
    ? "inline-flex max-w-full flex-wrap gap-0.5 rounded-lg border border-line bg-surface-2 p-0.5"
    : "flex flex-col gap-1"}
>
  {#each options as option (option.id)}
    {@const chosen = option.id === value}
    {#if layout === "row"}
      <ToggleGroup.Item
        value={encode(option.id)}
        class="h-7 rounded-md px-2.5 text-[12.5px] font-medium whitespace-nowrap transition-colors disabled:opacity-45 {chosen
          ? 'bg-surface-3 text-text shadow-[0_0_0_1px_var(--rl-line-strong)]'
          : 'text-muted hover:bg-surface-3/60 hover:text-text'}"
      >
        {option.label}
      </ToggleGroup.Item>
    {:else}
      <ToggleGroup.Item
        value={encode(option.id)}
        class="flex w-full items-center gap-2.5 rounded-lg border px-3 py-1.5 text-left transition-colors disabled:opacity-45 {chosen
          ? 'border-accent/45 bg-accent/10'
          : 'border-line hover:border-line-strong hover:bg-surface-2'}"
      >
        <span class="min-w-0 flex-1">
          <span class="block text-[12.5px] font-medium {chosen ? 'text-text' : 'text-muted'}">{option.label}</span>
          {#if option.hint}<span class="block text-[12px] text-faint">{option.hint}</span>{/if}
        </span>
        {#if chosen}<Check size={14} class="shrink-0 text-accent" />{/if}
      </ToggleGroup.Item>
    {/if}
  {/each}
</ToggleGroup.Root>
