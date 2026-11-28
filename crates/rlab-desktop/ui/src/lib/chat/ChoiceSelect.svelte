<script lang="ts" generics="T extends string">
  // A compact labelled select for one session setting (model, effort).
  import { Select } from "bits-ui";
  import { Check, ChevronsUpDown } from "@lucide/svelte";

  type Choice = { id: T; label: string; selected: boolean };
  let { label, choices, onchoose }: { label: string; choices: Choice[]; onchoose: (id: T) => void } = $props();

  const current = $derived(choices.find((choice) => choice.selected));
  const items = $derived(choices.map((choice) => ({ value: choice.id as string, label: choice.label })));

  function onValueChange(value: string) {
    const choice = choices.find((option) => option.id === value);
    if (choice && !choice.selected) onchoose(choice.id);
  }
</script>

<Select.Root type="single" value={current?.id ?? ""} {items} {onValueChange}>
  <Select.Trigger
    aria-label={label}
    class="flex h-7 min-w-0 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2 text-[12px] hover:border-line-strong data-[state=open]:border-accent/50"
  >
    <span class="text-faint">{label}</span>
    <span class="truncate font-medium">{current?.label ?? "Custom"}</span>
    <ChevronsUpDown size={12} class="shrink-0 text-faint" />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content sideOffset={4} class="z-50 min-w-36 rounded-lg border border-line bg-surface-3 p-1 shadow-panel">
      <Select.Viewport>
        {#each choices as choice (choice.id)}
          <Select.Item
            value={choice.id}
            label={choice.label}
            class="flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-[12.5px] outline-none data-[highlighted]:bg-surface-2"
          >
            {#snippet children({ selected })}
              <span class="flex-1">{choice.label}</span>
              {#if selected}<Check size={13} class="text-accent" />{/if}
            {/snippet}
          </Select.Item>
        {/each}
      </Select.Viewport>
    </Select.Content>
  </Select.Portal>
</Select.Root>
