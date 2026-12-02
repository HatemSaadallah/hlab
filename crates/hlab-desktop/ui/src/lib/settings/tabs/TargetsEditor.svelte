<script lang="ts">
  // One targets file as text, checked the way the Compute tab will read it.
  import { CircleAlert, Server } from "@lucide/svelte";
  import { commands, type SettingsFile } from "$lib/ipc/bindings";
  import { Check } from "../check.svelte";
  import CodeEditor from "../parts/CodeEditor.svelte";
  import SaveBar from "../parts/SaveBar.svelte";
  import Section from "../parts/Section.svelte";
  import type { SettingsSession } from "../session.svelte";

  type Props = { session: SettingsSession; id: "projectTargets" | "personalTargets"; file: SettingsFile; title: string; detail: string };
  let { session, id, file, title, detail }: Props = $props();
  const checked = new Check(
    () => session.drafts?.[id].value,
    () => commands.settingsCheckTargets(session.drafts![id].value),
  );
  const problem = $derived(checked.result);
  const example = '# For example:\n[targets.cluster]\nkind = "slurm"\nhost = "login.cluster.edu"\nworkdir = "/scratch/me/hlab"';

  function save() {
    if (!problem) void session.save(id);
  }
</script>

<Section {title} icon={Server} {detail}>
  <p class="selectable -mt-2 truncate font-mono text-[11.5px] text-faint" title={file.path}>{file.path}{file.exists ? "" : " (not created yet)"}</p>
  <CodeEditor label={title} bind:value={session.drafts![id].value} rows={11} invalid={Boolean(problem)} problemLine={problem?.line} placeholder={example} onsubmit={save} />
  {#if problem}
    <p class="selectable flex items-center gap-1.5 text-[12px] text-danger" role="alert">
      <CircleAlert size={13} class="shrink-0" />{problem.line ? `Line ${problem.line}: ` : ""}{problem.message}
    </p>
  {/if}
  {#snippet footer()}
    <SaveBar
      label="Save"
      shortcut="Ctrl+Enter"
      dirty={session.dirty(id)}
      stale={session.stale(id)}
      busy={session.busy === id}
      blocked={Boolean(problem)}
      notice={session.notices[id]}
      onsave={save}
      ondiscard={() => session.discard(id)}
    />
  {/snippet}
</Section>
