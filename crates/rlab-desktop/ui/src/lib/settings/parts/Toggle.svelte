<script lang="ts">
  import { Switch } from "bits-ui";

  type Props = { label: string; checked: boolean; disabled?: boolean; onchange: (checked: boolean) => void };
  let { label, checked, disabled = false, onchange }: Props = $props();
</script>

<Switch.Root
  {checked}
  onCheckedChange={onchange}
  {disabled}
  aria-label={label}
  class="relative inline-flex h-5.5 w-10 shrink-0 items-center rounded-full border border-line-strong bg-surface-3 transition-colors data-[state=checked]:border-accent data-[state=checked]:bg-accent disabled:opacity-50"
>
  <Switch.Thumb
    class="pointer-events-none block size-4 translate-x-0.5 rounded-full bg-text shadow transition-transform duration-150 data-[state=checked]:translate-x-[19px] data-[state=checked]:bg-accent-fg"
  />
</Switch.Root>
