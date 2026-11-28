<script lang="ts">
  // Preset models as one click each, plus a field for any other model id. Picking a
  // preset saves at once; a typed id saves with Apply or Enter.
  import type { ModelPicker } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import ChoiceGroup from "./ChoiceGroup.svelte";

  type Props = { picker: ModelPicker; label: string; onpick: (model: string) => void; disabled?: boolean; blankHint?: string };
  let { picker, label, onpick, disabled = false, blankHint = "Leave blank for the default" }: Props = $props();

  let custom = $state("");
  // Only follow the saved model when it changes, so a refresh never wipes what is typed.
  let syncedFrom: string | undefined;
  $effect(() => {
    const saved = picker.currentIsPreset ? "" : picker.current;
    if (saved !== syncedFrom) {
      syncedFrom = saved;
      custom = saved;
    }
  });

  const typed = $derived(custom.trim());
  const changed = $derived(typed !== "" && typed !== picker.current);

  function apply() {
    if (changed) onpick(typed);
  }
</script>

<div class="space-y-2">
  <ChoiceGroup
    options={picker.presets}
    value={picker.currentIsPreset ? picker.current : null}
    label="{label} presets"
    {disabled}
    onpick={(id) => onpick(id)}
  />
  <div class="flex items-center gap-2">
    <label class="flex h-8 min-w-0 flex-1 items-center rounded-lg border bg-surface-2 px-2.5 focus-within:border-accent/60 {picker.currentIsPreset ? 'border-line' : 'border-accent/45'}">
      <span class="sr-only">{label}: another model id</span>
      <input
        bind:value={custom}
        {disabled}
        placeholder="Another model id"
        title={blankHint}
        spellcheck="false"
        autocomplete="off"
        class="min-w-0 flex-1 bg-transparent font-mono text-[12.5px] outline-none placeholder:font-sans placeholder:text-faint disabled:opacity-45"
        onkeydown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            apply();
          }
        }}
      />
    </label>
    <Button size="sm" variant={changed ? "primary" : "secondary"} disabled={disabled || !changed} onclick={apply}>Use this model</Button>
  </div>
</div>
