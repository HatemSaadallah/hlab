<script lang="ts">
  // What does the work: the selected substep's backend, the project default, and the
  // model, effort and permissions every substep shares.
  import { ArrowRightLeft } from "@lucide/svelte";
  import { commands, type WorkMenu } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import ChoiceGroup from "./ChoiceGroup.svelte";
  import { Edit } from "./edit.svelte";
  import MenuFooter from "./MenuFooter.svelte";
  import MenuState from "./MenuState.svelte";
  import ModelPicker from "./ModelPicker.svelte";
  import Section from "./Section.svelte";

  let { onchanged }: { onchanged: () => void } = $props();

  const menu = new Live(() => commands.workMenu());
  const edit = new Edit(() => {
    void menu.refresh();
    onchanged();
  });
  const off = $derived(edit.busy || Boolean(menu.data?.blocked));
</script>

<MenuState live={menu} blocked={menu.data?.blocked}>
  {#snippet children(data: WorkMenu)}
    <div class="space-y-4 p-4">
      {#if data.substep}
        {@const substep = data.substep}
        <Section title="This substep" hint={substep.title}>
          <ChoiceGroup
            options={data.backends}
            value={substep.backend}
            label="Backend for this substep"
            disabled={off}
            onpick={(backend) => edit.run(() => commands.setSubstepBackend(substep.cardId, backend))}
          />
          {#if substep.pendingSwitch}
            <p class="flex items-center gap-1.5 text-[12px] text-warning"><ArrowRightLeft size={13} />{substep.pendingSwitch}</p>
          {/if}
        </Section>
      {/if}

      <Section title="Project default" hint="for substeps without their own choice">
        <ChoiceGroup
          options={data.backends}
          value={data.projectBackend}
          label="Project default backend"
          disabled={off}
          onpick={(backend) => edit.run(() => commands.setProjectBackend(backend))}
        />
      </Section>

      <Section title="Model on {data.modelBackendLabel}" hint="shared by every substep on {data.modelBackendLabel}">
        <ModelPicker
          picker={data.model}
          label="Work model"
          disabled={off}
          onpick={(model) => edit.run(() => commands.setWorkModel(data.modelBackend, model))}
        />
      </Section>

      <Section title="Effort" hint="Claude and Codex">
        {#if data.efforts.length > 0}
          <ChoiceGroup
            options={data.efforts}
            value={data.effort}
            label="Effort"
            disabled={off}
            onpick={(effort) => edit.run(() => commands.setWorkEffort(effort))}
          />
        {:else}
          <p class="text-[12.5px] text-muted">AGY has no effort setting.</p>
        {/if}
      </Section>

      <Section title="Permissions" hint="from each agent's next start">
        <ChoiceGroup
          options={data.permissions}
          value={data.permission}
          label="Permissions"
          layout="list"
          disabled={off}
          onpick={(mode) => edit.run(() => commands.setPermissionMode(mode))}
        />
      </Section>
    </div>
  {/snippet}
</MenuState>
<MenuFooter {edit} note="A working agent finishes its turn before a change applies." />
