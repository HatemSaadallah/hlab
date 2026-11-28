<script lang="ts" generics="T extends string">
  // A row of choices where one is picked; arrow keys move between them. The picked
  // choice's hint shows below, so each option explains itself without clutter.
  import { RadioGroup } from "bits-ui";
  import type { SettingsChoice } from "$lib/ipc/bindings";

  type Props = { label: string; choices: SettingsChoice<T>[]; value: T; showHint?: boolean; disabled?: boolean };
  let { label, choices, value = $bindable(), showHint = true, disabled = false }: Props = $props();
  const picked = $derived(choices.find((choice) => choice.value === value));
</script>

<div class="space-y-1.5">
  <RadioGroup.Root
    bind:value={() => value, (next) => (value = next as T)}
    orientation="horizontal"
    aria-label={label}
    {disabled}
    class="inline-flex flex-wrap gap-1 rounded-lg border border-line bg-surface-2 p-1"
  >
    {#each choices as choice (choice.value)}
      <RadioGroup.Item
        value={choice.value}
        class="h-7 rounded-md px-3 text-[12.5px] font-medium text-muted transition-colors hover:text-text data-[state=checked]:bg-surface data-[state=checked]:text-text data-[state=checked]:shadow-[0_0_0_1px_var(--rl-line-strong)] disabled:opacity-50"
      >
        {choice.label}
      </RadioGroup.Item>
    {/each}
  </RadioGroup.Root>
  {#if showHint && picked?.hint}<p class="text-[12px] text-muted">{picked.hint}</p>{/if}
</div>
