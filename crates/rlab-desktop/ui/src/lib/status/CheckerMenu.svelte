<script lang="ts">
  // Independent checks on or off, and the first checker's backend and model, with a
  // warning when its model is a backend default Assay cannot verify.
  import { TriangleAlert } from "@lucide/svelte";
  import { commands, type CheckerMenu } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import ChoiceGroup from "./ChoiceGroup.svelte";
  import { Edit } from "./edit.svelte";
  import MenuFooter from "./MenuFooter.svelte";
  import MenuState from "./MenuState.svelte";
  import ModelPicker from "./ModelPicker.svelte";
  import Section from "./Section.svelte";

  let { onchanged }: { onchanged: () => void } = $props();

  const menu = new Live(() => commands.checkerMenu());
  const edit = new Edit(() => {
    void menu.refresh();
    onchanged();
  });
  const off = $derived(edit.busy || Boolean(menu.data?.blocked));
  const switches = [
    { id: "on", label: "On" },
    { id: "off", label: "Off" },
  ] as const;
</script>

<MenuState live={menu} blocked={menu.data?.blocked}>
  {#snippet children(data: CheckerMenu)}
    <div class="space-y-5 p-4">
      <Section title="Independent checks">
        <div class="flex items-center gap-3">
          <div class="shrink-0">
            <ChoiceGroup
              options={[...switches]}
              value={data.enabled === null ? null : data.enabled ? "on" : "off"}
              label="Independent checks"
              disabled={off || data.enabled === null}
              onpick={(choice) => edit.run(() => commands.setChecksEnabled(choice === "on"))}
            />
          </div>
          <p class="min-w-0 flex-1 text-[12px] text-faint">
            {#if data.enabled === false}
              Substeps count as done without a second opinion.
            {:else}
              Another agent reviews each substep before it counts as done.
            {/if}
          </p>
        </div>
      </Section>

      <Section title="Runs on">
        <ChoiceGroup
          options={data.backends}
          value={data.backend}
          label="Checker backend"
          disabled={off}
          onpick={(backend) => edit.run(() => commands.setCheckerBackend(backend))}
        />
      </Section>

      {#if data.model}
        <Section title="Model">
          <ModelPicker picker={data.model} label="Checker model" disabled={off} onpick={(model) => edit.run(() => commands.setCheckerModel(model))} />
        </Section>
      {:else}
        <p class="text-[12.5px] text-muted">A custom command picks its own model; edit its command line in Settings.</p>
      {/if}

      <div class="rounded-lg bg-surface-2 px-3 py-2 text-[12.5px]">
        <p><span class="text-muted">Checks with</span> <span class="font-medium">{data.summary}</span></p>
        {#if data.detail}<p class="text-[12px] text-faint">{data.detail}</p>{/if}
        <p class="mt-1 text-[12px] text-faint">Editing the first checker, “{data.name}”.</p>
      </div>

      {#if data.warning}
        <p role="note" class="flex items-start gap-2 rounded-lg border border-warning/30 bg-warning/10 px-3 py-2 text-[12.5px] text-text">
          <TriangleAlert size={15} class="mt-0.5 shrink-0 text-warning" />
          <span>{data.warning}</span>
        </p>
      {/if}
    </div>
  {/snippet}
</MenuState>
<MenuFooter {edit} note="Applies to the next check that starts." />
