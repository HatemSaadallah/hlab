<script lang="ts">
  // Project tab: the name Assay shows, and the whole project config as text.
  import { CircleAlert, FileCog, FolderPen } from "@lucide/svelte";
  import { commands, type SettingsView } from "$lib/ipc/bindings";
  import { Check } from "../check.svelte";
  import CodeEditor from "../parts/CodeEditor.svelte";
  import Field from "../parts/Field.svelte";
  import SaveBar from "../parts/SaveBar.svelte";
  import Section from "../parts/Section.svelte";
  import TextInput from "../parts/TextInput.svelte";
  import type { SettingsSession } from "../session.svelte";
  import NoProject from "./NoProject.svelte";

  let { session, view }: { session: SettingsSession; view: SettingsView } = $props();
  const nameProblem = new Check(
    () => session.drafts?.projectName.value,
    () => commands.settingsCheckProjectName(session.drafts!.projectName.value),
  );
  const tomlProblem = new Check(
    () => session.drafts?.projectConfig.value,
    () => commands.settingsCheckProjectConfig(session.drafts!.projectConfig.value),
  );
  const toml = $derived(tomlProblem.result);

  function saveName() {
    if (!nameProblem.result) void session.save("projectName");
  }

  function saveConfig() {
    if (!toml) void session.save("projectConfig");
  }
</script>

{#if !view.project}
  <NoProject what="edit its settings" />
{:else}
  {@const project = view.project}
  <div class="space-y-4">
    <Section title="Name" icon={FolderPen} detail="How Assay shows this project. The folder keeps its name ({project.folderName}).">
      <Field label="Display name" for="project-name" error={session.dirty("projectName") ? nameProblem.result : null}>
        <TextInput id="project-name" bind:value={session.drafts!.projectName.value} invalid={Boolean(nameProblem.result)} onsubmit={saveName} />
      </Field>
      {#snippet footer()}
        <SaveBar
          label="Save name"
          dirty={session.dirty("projectName")}
          stale={session.stale("projectName")}
          busy={session.busy === "projectName"}
          blocked={Boolean(nameProblem.result)}
          notice={session.notices.projectName}
          onsave={saveName}
          ondiscard={() => session.discard("projectName")}
        />
      {/snippet}
    </Section>

    <Section title="Project config" icon={FileCog} detail="Every project setting, including [check], [rules] and the tables the other tabs edit.">
      <p class="selectable -mt-2 truncate font-mono text-[11.5px] text-faint" title={project.config.path}>{project.config.path}</p>
      <CodeEditor
        label="Project config"
        bind:value={session.drafts!.projectConfig.value}
        rows={16}
        invalid={Boolean(toml)}
        problemLine={toml?.line}
        placeholder={project.config.exists ? "" : "# The file does not exist yet; saving creates it."}
        onsubmit={saveConfig}
      />
      {#if toml}
        <p class="flex items-center gap-1.5 text-[12px] text-danger" role="alert">
          <CircleAlert size={13} />{toml.line ? `Line ${toml.line}: ` : ""}{toml.message}
        </p>
      {/if}
      {#snippet footer()}
        <SaveBar
          label="Save project config"
          shortcut="Ctrl+Enter"
          dirty={session.dirty("projectConfig")}
          stale={session.stale("projectConfig")}
          busy={session.busy === "projectConfig"}
          blocked={Boolean(toml)}
          notice={session.notices.projectConfig}
          onsave={saveConfig}
          ondiscard={() => session.discard("projectConfig")}
        />
      {/snippet}
    </Section>
  </div>
{/if}
