<script lang="ts">
  // What does the work: the selected substep's backend, the project default, and the
  // model, effort and permissions every substep shares.
  import { ArrowRightLeft, TriangleAlert } from "@lucide/svelte";
  import { commands, type PermissionChoice, type PermissionOption, type WorkMenu } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import ChoiceGroup from "./ChoiceGroup.svelte";
  import { Edit } from "./edit.svelte";
  import MenuFooter from "./MenuFooter.svelte";
  import MenuState from "./MenuState.svelte";
  import ModelPicker from "./ModelPicker.svelte";
  import Section from "./Section.svelte";

  let { onchanged }: { onchanged: () => void } = $props();

  const menu = new Live(() => commands.workMenu());
  /** When a working agent takes a new model. */
  let when = $state<"now" | "after">("now");
  const edit = new Edit(() => {
    void menu.refresh();
    onchanged();
  });
  const off = $derived(edit.busy || Boolean(menu.data?.blocked));
  // A mode that must be confirmed (skipping every prompt) waits here until it is.
  let asking = $state<PermissionOption | null>(null);

  function pickPermission(options: PermissionOption[], mode: PermissionChoice) {
    const option = options.find((candidate) => candidate.id === mode);
    if (option?.confirm) asking = option;
    else void edit.run(() => commands.setPermissionMode(mode));
  }

  function confirmPermission() {
    const mode = asking!.id;
    asking = null;
    void edit.run(() => commands.setPermissionMode(mode));
  }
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
        {#if data.substep?.working}
          <div class="mb-3 space-y-1.5">
            <ChoiceGroup
              options={[
                { id: "now", label: "Now" },
                { id: "after", label: "After this turn" },
              ]}
              value={when}
              label="When the selected substep's agent switches"
              disabled={off}
              onpick={(next) => (when = next)}
            />
            <p class="text-[12px] text-muted">
              {#if when === "after"}
                {data.substep.title} keeps its model until it finishes what it is doing now.
              {:else if data.modelBackend === "claude"}
                {data.substep.title} uses the new model from its next step; its work carries on.
              {:else}
                {data.substep.title}'s current step stops, and it carries on with the new model.
              {/if}
            </p>
          </div>
        {/if}
        <ModelPicker
          picker={data.model}
          label="Work model"
          disabled={off}
          onpick={(model) => edit.run(() => commands.setWorkModel(data.modelBackend, model, when === "now" && (data.substep?.working ?? false)))}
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
          disabled={off || asking !== null}
          onpick={(mode) => pickPermission(data.permissions, mode)}
        />
        {#if asking}
          <div role="alertdialog" aria-label="{asking.label}?" class="rounded-lg border border-warning/35 bg-warning/8 p-3">
            <p class="flex items-center gap-1.5 text-[12.5px] font-medium"><TriangleAlert size={13} class="shrink-0 text-warning" />{asking.label}?</p>
            <p class="mt-1 text-[12px] leading-relaxed text-muted">{asking.confirm}</p>
            <div class="mt-2.5 flex justify-end gap-1.5">
              <Button size="sm" variant="ghost" onclick={() => (asking = null)}>Cancel</Button>
              <Button size="sm" variant="primary" onclick={confirmPermission}>{asking.label}</Button>
            </div>
          </div>
        {/if}
      </Section>
    </div>
  {/snippet}
</MenuState>
<MenuFooter {edit} note="A new model can apply now; other changes wait until a working agent finishes its turn." />
