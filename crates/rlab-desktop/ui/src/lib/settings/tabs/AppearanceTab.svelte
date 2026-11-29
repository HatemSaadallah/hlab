<script lang="ts">
  // Appearance tab: changes apply and save at once; nothing to confirm.
  import { Check as Tick, Palette, RotateCcw, Type } from "@lucide/svelte";
  import { commands, type ColorSet } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { adjust, appearance, change, reset } from "../appearance.svelte";
  import { Check } from "../check.svelte";
  import { same } from "../drafts";
  import Section from "../parts/Section.svelte";
  import Stepper from "../parts/Stepper.svelte";
  import TextInput from "../parts/TextInput.svelte";

  const view = $derived(appearance.view);
  let colors = $state<ColorSet>({ background: "", surface: "", text: "", accent: "" });
  let shownFor = "";
  const fields: { key: keyof ColorSet; label: string }[] = [
    { key: "background", label: "Background" },
    { key: "surface", label: "Panels" },
    { key: "text", label: "Text" },
    { key: "accent", label: "Accent" },
  ];

  // The inputs follow the preset until the researcher types; a new preset resets them.
  $effect(() => {
    if (!view) return;
    const key = `${view.preset}:${JSON.stringify(view.colors)}`;
    if (key !== shownFor) {
      shownFor = key;
      colors = { ...view.colors };
    }
  });

  const problems = new Check(
    () => colors,
    async () => {
      const entries = await Promise.all(fields.map(async ({ key }) => [key, await commands.appearanceCheckColor(colors[key])] as const));
      const data: Partial<Record<keyof ColorSet, string>> = {};
      for (const [key, result] of entries) if (result.status === "ok" && result.data) data[key] = result.data;
      return { status: "ok" as const, data };
    },
  );
  const invalid = $derived(Object.keys(problems.result ?? {}).length > 0);
  const edited = $derived(view ? !same(colors, view.colors) : false);

  function applyColors() {
    if (!invalid && edited) void change(() => commands.appearanceSetColors(colors));
  }

  function pickerValue(text: string): string {
    return /^#?[0-9a-f]{6}$/i.test(text.trim()) ? `#${text.trim().replace("#", "").toLowerCase()}` : "#000000";
  }
</script>

{#if !view}
  <div class="space-y-4"><Skeleton class="h-40 w-full" /><Skeleton class="h-56 w-full" /></div>
{:else}
  <div class="space-y-4">
    {#if appearance.error || view.problem}
      <p class="selectable rounded-lg bg-danger/10 px-3 py-2 text-[12.5px] text-danger" role="alert">{appearance.error ?? view.problem}</p>
    {/if}

    <Section title="Theme" icon={Palette} detail="Shared with every Assay window. The top bar's sun and moon switch between a light and a dark theme.">
      <div class="grid grid-cols-2 gap-3 lg:grid-cols-4" role="radiogroup" aria-label="Theme">
        {#each view.presets as preset (preset.id)}
          {@const active = preset.id === view.preset}
          <button
            type="button"
            role="radio"
            aria-checked={active}
            class="group overflow-hidden rounded-xl border text-left transition-[border-color,box-shadow] {active
              ? 'border-accent shadow-[0_0_0_3px_color-mix(in_srgb,var(--rl-accent)_25%,transparent)]'
              : 'border-line hover:border-line-strong'}"
            onclick={() => change(() => commands.appearanceSetPreset(preset.id))}
          >
            <div class="flex h-20 gap-2 p-2.5" style:background={preset.swatch.background}>
              <div class="flex-1 space-y-1.5 rounded-md p-2" style:background={preset.swatch.surface}>
                <div class="h-1.5 w-3/4 rounded-full" style:background={preset.swatch.text}></div>
                <div class="h-1.5 w-1/2 rounded-full opacity-50" style:background={preset.swatch.text}></div>
                <div class="mt-2 h-3 w-10 rounded" style:background={preset.swatch.accent}></div>
              </div>
            </div>
            <div class="flex items-center gap-2 border-t border-line bg-surface-2 px-3 py-2">
              <span class="text-[12.5px] font-medium">{preset.name}</span>
              {#if preset.custom}<span class="text-[11.5px] text-faint">custom</span>{/if}
              {#if active}<Tick size={14} class="ml-auto text-accent" />{/if}
            </div>
          </button>
        {/each}
      </div>
    </Section>

    <Section title="Colours" detail="Your own colours for the {view.presets.find((p) => p.id === view.preset)?.name} theme. Lines, muted text and hovers are worked out from these.">
      <div class="grid gap-x-5 gap-y-3 sm:grid-cols-2">
        {#each fields as field (field.key)}
          {@const problem = problems.result?.[field.key]}
          <div class="space-y-1">
            <label class="text-[12.5px] font-medium" for="color-{field.key}">{field.label}</label>
            <div class="flex items-center gap-2">
              <input
                type="color"
                aria-label="Pick the {field.label.toLowerCase()} colour"
                class="size-8.5 shrink-0 cursor-pointer rounded-lg border border-line bg-surface-2 p-1"
                value={pickerValue(colors[field.key])}
                oninput={(event) => (colors[field.key] = event.currentTarget.value.toUpperCase())}
              />
              <TextInput id="color-{field.key}" mono bind:value={colors[field.key]} invalid={Boolean(problem)} onsubmit={applyColors} />
            </div>
            {#if problem}<p class="text-[12px] text-danger">{problem}</p>{/if}
          </div>
        {/each}
      </div>
      <div class="flex items-center gap-2">
        <Button variant="primary" disabled={invalid || !edited} onclick={applyColors}>Apply colours</Button>
        <Button variant="ghost" disabled={!view.custom && !edited} onclick={() => change(() => commands.appearanceResetColors())}>
          <RotateCcw size={14} />Use the theme's colours
        </Button>
      </div>
    </Section>

    <Section title="Size and shape" icon={Type}>
      <div class="divide-y divide-line">
        {#each view.settings as setting (setting.id)}
          <div class="flex items-center gap-4 py-3 first:pt-0 last:pb-0">
            <div class="min-w-0 flex-1">
              <p class="text-[13px] font-medium">{setting.label}</p>
              <p class="text-[12px] text-muted">{setting.hint}</p>
            </div>
            {#if setting.value !== setting.default}
              <button
                type="button"
                class="text-[12px] text-muted underline-offset-2 hover:text-text hover:underline"
                onclick={() => reset(setting.id)}>Reset</button
              >
            {/if}
            <Stepper
              label={setting.label}
              display={setting.display}
              atMin={setting.value <= setting.min}
              atMax={setting.value >= setting.max}
              down={() => adjust(setting.id, -1)}
              up={() => adjust(setting.id, 1)}
            />
          </div>
        {/each}
      </div>
    </Section>
  </div>
{/if}
