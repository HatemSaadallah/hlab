<script lang="ts">
  // The project lead's backend and its own model, kept apart from the substeps' model.
  import { commands, type LeadMenu } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import ChoiceGroup from "./ChoiceGroup.svelte";
  import { Edit } from "./edit.svelte";
  import MenuFooter from "./MenuFooter.svelte";
  import MenuState from "./MenuState.svelte";
  import ModelPicker from "./ModelPicker.svelte";
  import Section from "./Section.svelte";

  let { onchanged }: { onchanged: () => void } = $props();

  const menu = new Live(() => commands.leadMenu());
  const edit = new Edit(() => {
    void menu.refresh();
    onchanged();
  });
  const off = $derived(edit.busy || Boolean(menu.data?.blocked));
</script>

<MenuState live={menu} blocked={menu.data?.blocked}>
  {#snippet children(data: LeadMenu)}
    <div class="space-y-5 p-4">
      <Section title="Backend">
        <ChoiceGroup
          options={data.backends}
          value={data.backend}
          label="Lead backend"
          disabled={off}
          onpick={(backend) => edit.run(() => commands.setLeadBackend(backend))}
        />
      </Section>
      <Section title="Model on {data.backendLabel}" hint="only the lead; substeps keep theirs">
        <ModelPicker
          picker={data.model}
          label="Lead model"
          blankHint="Leave blank to use the work model"
          disabled={off}
          onpick={(model) => edit.run(() => commands.setLeadModel(data.backend, model))}
        />
        <p class="text-[12px] text-faint">
          “Same as work” is <span class="font-mono text-muted">{data.workModel}</span> on {data.backendLabel} right now.
        </p>
      </Section>
    </div>
  {/snippet}
</MenuState>
<MenuFooter {edit} note="The lead switches once its current turn ends." />
