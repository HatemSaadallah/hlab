<script lang="ts">
  // Skills tab: which skills (SKILL.md folders) the lead, the planner, the substep agents
  // and the checker get in this project, pack by pack, and what each backend honours.
  import { CircleCheck, TriangleAlert, WandSparkles } from "@lucide/svelte";
  import type { RoleId, SettingsView, SkillsForm } from "$lib/ipc/bindings";
  import { ui } from "$lib/shell/ui.svelte";
  import SaveBar from "../parts/SaveBar.svelte";
  import Section from "../parts/Section.svelte";
  import type { SettingsSession } from "../session.svelte";
  import { toggled } from "../skills";
  import NoProject from "./NoProject.svelte";
  import SkillPackCard from "./SkillPackCard.svelte";

  let { session, view }: { session: SettingsSession; view: SettingsView } = $props();
  const skills = $derived(view.skills);
  const form = $derived(session.drafts!.skills.value as SkillsForm);
  const locked = $derived(Boolean(skills?.locked));
  const dirty = $derived(session.dirty("skills"));

  function set(role: RoleId, id: string, on: boolean) {
    session.drafts!.skills.value = toggled(form, role, id, on);
  }

  function save() {
    if (!locked) void session.save("skills");
  }
</script>

{#if !skills || !view.project}
  <NoProject what="choose the skills its agents get" />
{:else}
  <div class="space-y-4">
    {#if skills.locked}
      <div class="flex items-start gap-3 rounded-panel border border-danger/30 bg-danger/10 px-4 py-3 text-[12.5px]" role="alert">
        <TriangleAlert size={16} class="mt-0.5 shrink-0 text-danger" />
        <div class="min-w-0 flex-1 space-y-1">
          <p class="font-medium text-danger">Saving is off, so the project's skill choice is not replaced.</p>
          <p class="selectable text-muted">{skills.locked}</p>
        </div>
        <button type="button" class="shrink-0 font-medium text-danger underline-offset-2 hover:underline" onclick={() => (ui.settingsTab = "project")}>
          Fix it in Project
        </button>
      </div>
    {/if}

    <Section
      title="How agents get skills"
      icon={WandSparkles}
      detail="Each session gets its role's skills from .rlab/state/skills, so Claude Code, Codex and AGY agents in the same role see the same ones. The choice is saved in .rlab/rlab.toml with each pack's version."
    >
      {#if skills.usingDefaults}
        <p class="rounded-lg bg-info/10 px-3 py-2 text-[12.5px] leading-relaxed text-info">
          This project has not chosen skills yet, so each role gets Assay's defaults. Saving records them.
        </p>
      {/if}
      <ul class="space-y-2.5">
        {#each skills.backends as note (note.backend)}
          <li class="flex items-start gap-2.5 text-[12.5px] leading-relaxed">
            {#if note.limited}
              <TriangleAlert size={14} class="mt-0.5 shrink-0 text-warning" />
            {:else}
              <CircleCheck size={14} class="mt-0.5 shrink-0 text-success" />
            {/if}
            <p><span class="font-medium text-text">{note.backend}</span> <span class="text-muted">{note.text}</span></p>
          </li>
        {/each}
      </ul>
    </Section>

    {#if skills.problems.length > 0}
      <div class="space-y-1 rounded-panel border border-warning/30 bg-warning/10 px-4 py-3 text-[12.5px]" role="status">
        {#each skills.problems as problem (problem)}
          <p class="selectable flex items-start gap-2 text-warning"><TriangleAlert size={14} class="mt-0.5 shrink-0" />{problem}</p>
        {/each}
      </div>
    {/if}

    {#each skills.packs as pack (pack.id)}
      <SkillPackCard
        {pack}
        roles={skills.roles}
        {form}
        disabled={locked}
        installing={session.busy === "install"}
        installNotice={session.notices.install}
        onchange={set}
        oninstall={() => session.installSuperpowers()}
      />
    {/each}

    <!-- Stays in view while there are edits to save, however far down the list is. -->
    <div class="z-10 rounded-panel border border-line bg-surface px-4 py-3 shadow-panel {dirty ? 'sticky bottom-3 border-line-strong' : ''}">
      <SaveBar
        label="Save skills"
        {dirty}
        stale={session.stale("skills")}
        busy={session.busy === "skills"}
        blocked={locked}
        notice={session.notices.skills}
        shortcut="Ctrl+S"
        onsave={save}
        ondiscard={() => session.discard("skills")}
      />
    </div>
  </div>
{/if}
