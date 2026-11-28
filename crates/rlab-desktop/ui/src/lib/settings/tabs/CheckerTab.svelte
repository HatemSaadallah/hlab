<script lang="ts">
  // Core checker tab: whether substeps are checked independently, and by what.
  import { CircleAlert, CircleCheck, ShieldCheck } from "@lucide/svelte";
  import type { SettingsView } from "$lib/ipc/bindings";
  import Field from "../parts/Field.svelte";
  import SaveBar from "../parts/SaveBar.svelte";
  import Section from "../parts/Section.svelte";
  import Segmented from "../parts/Segmented.svelte";
  import TextInput from "../parts/TextInput.svelte";
  import Toggle from "../parts/Toggle.svelte";
  import type { SettingsSession } from "../session.svelte";
  import NoProject from "./NoProject.svelte";

  let { session, view }: { session: SettingsSession; view: SettingsView } = $props();
  const checker = $derived(view.checker);
  const notice = $derived(session.notices.checks);

  function save() {
    void session.save("checker");
  }
</script>

{#if !checker || !view.project}
  <NoProject what="choose its core checker" />
{:else}
  <div class="space-y-4">
    <Section title="Independent checks" icon={ShieldCheck} detail="A second agent reviews each substep's work before it counts as done.">
      {#snippet aside()}
        <Toggle
          label="Independent checks"
          checked={checker.checks !== "off"}
          disabled={checker.checks === "unreadable" || session.busy === "checks"}
          onchange={(on) => session.setChecks(on)}
        />
      {/snippet}
      <p class="text-[12.5px] leading-relaxed text-muted">
        {#if checker.checks === "unreadable"}
          The checker settings cannot be read, so this switch is off until the project config is fixed.
        {:else if checker.checks === "on"}
          On. You can still skip a single check from a substep's activity.
        {:else}
          Off. Substeps count as done without a check, and the decision log records each one as skipped.
        {/if}
      </p>
      {#if notice}
        <p class="flex items-center gap-1.5 text-[12.5px] {notice.tone === 'success' ? 'text-success' : 'text-danger'}" aria-live="polite">
          {#if notice.tone === "success"}<CircleCheck size={14} />{:else}<CircleAlert size={14} />{/if}{notice.text}
        </p>
      {/if}
    </Section>

    <Section title="Core checker" detail="The program that runs the check: {checker.name} in .rlab/rlab.toml.">
      {#if checker.problem}
        <p class="selectable rounded-lg bg-danger/10 px-3 py-2 text-[12.5px] text-danger" role="alert">{checker.problem}</p>
      {/if}
      <Field label="Program">
        <Segmented label="Checker program" choices={checker.programs} bind:value={session.drafts!.checker.value.program} />
      </Field>
      <Field label="Model" for="checker-model" hint="Blank uses the program's own default. A custom command keeps its details in the project config.">
        <TextInput id="checker-model" mono placeholder="Program default" bind:value={session.drafts!.checker.value.model} onsubmit={save} />
      </Field>
      {#snippet footer()}
        <SaveBar
          label="Save core checker"
          dirty={session.dirty("checker")}
          stale={session.stale("checker")}
          busy={session.busy === "checker"}
          blocked={checker.checks === "unreadable"}
          notice={session.notices.checker}
          onsave={save}
          ondiscard={() => session.discard("checker")}
        />
      {/snippet}
    </Section>
  </div>
{/if}
