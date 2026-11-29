<script lang="ts">
  // One pack of skills (an installed plugin, your own skills, or the project's) with a
  // switch per role for each skill, and Install when superpowers is missing.
  import { CircleAlert, CircleCheck, Download, FolderGit, Info, Package, UserRound } from "@lucide/svelte";
  import type { RoleId, RoleView, SkillPack, SkillsForm } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Toggle from "../parts/Toggle.svelte";
  import type { Notice } from "../session.svelte";
  import { countOn, isOn, skillTitle } from "../skills";

  type Props = {
    pack: SkillPack;
    roles: RoleView[];
    form: SkillsForm;
    disabled: boolean;
    installing: boolean;
    installNotice?: Notice;
    onchange: (role: RoleId, id: string, on: boolean) => void;
    oninstall: () => void;
  };
  let { pack, roles, form, disabled, installing, installNotice, onchange, oninstall }: Props = $props();

  const Icon = $derived(pack.id === "personal" ? UserRound : pack.id === "project" ? FolderGit : Package);
  const offerInstall = $derived(pack.id === "superpowers" && !pack.installed);
  const ids = $derived(pack.skills.map((skill) => skill.id));
  const count = $derived(pack.skills.filter((skill) => skill.installed).length);
</script>

<section class="overflow-hidden rounded-panel border border-line bg-surface shadow-panel" aria-label="{pack.title} skills">
  <header class="flex items-start gap-3 px-5 pt-4 pb-3.5">
    <div class="mt-0.5 grid size-7 shrink-0 place-items-center rounded-lg bg-surface-3 text-muted">
      <Icon size={15} />
    </div>
    <div class="min-w-0 flex-1">
      <h3 class="flex flex-wrap items-center gap-2 text-[13.5px] font-semibold">
        {pack.title}
        {#if pack.version}<Badge class="tabular-nums">{pack.version}</Badge>{/if}
        {#if !pack.installed}<Badge tone="warning">Not installed</Badge>{/if}
      </h3>
      <p class="mt-0.5 text-[12.5px] text-muted">
        {pack.source}{#if pack.installed}{" · "}<span class="tabular-nums">{count}</span> {count === 1 ? "skill" : "skills"}{/if}
      </p>
      {#if pack.savedVersion}
        <p class="mt-1 text-[12px] text-warning">
          {#if pack.installed}This choice was saved with version {pack.savedVersion}; agents now get {pack.version}. Saving records {pack.version}.
          {:else}This choice was saved with version {pack.savedVersion}.{/if}
        </p>
      {/if}
    </div>
  </header>

  {#if offerInstall}
    <div class="mx-5 mb-4 space-y-3 rounded-lg border border-line bg-surface-2/60 px-4 py-3.5">
      <p class="text-[12.5px] leading-relaxed text-muted">
        Superpowers is not installed on this computer. It gives Assay's default skills: test-driven development and
        debugging for substep agents, brainstorming and plan writing for the planner. Installing adds it to your
        Claude Code for all projects; the defaults then apply here.
      </p>
      <div class="flex flex-wrap items-center gap-3">
        <Button variant="primary" busy={installing} onclick={oninstall}><Download size={14} />Install superpowers</Button>
        <code class="selectable font-mono text-[11.5px] text-faint">claude plugin install superpowers@claude-plugins-official</code>
      </div>
    </div>
  {/if}

  {#if pack.id === "superpowers" && installNotice}
    <p class="mx-5 mb-3.5 flex items-start gap-1.5 text-[12.5px] {installNotice.tone === 'success' ? 'text-success' : 'text-danger'}" aria-live="polite">
      {#if installNotice.tone === "success"}<CircleCheck size={14} class="mt-px shrink-0" />{:else}<CircleAlert size={14} class="mt-px shrink-0" />{/if}
      <span class="selectable">{installNotice.text}</span>
    </p>
  {/if}

  {#if pack.skills.length > 0}
    <div class="grid grid-cols-[minmax(0,1fr)_repeat(4,76px)] items-center border-y border-line bg-surface-2/60 px-5 py-2 text-[11.5px] font-medium text-faint">
      <span>Skill</span>
      {#each roles as role (role.id)}
        <span class="text-center" title={role.detail}>
          {role.label}
          <span class="block text-[11px] font-normal tabular-nums">{countOn(form, role.id, ids)} on</span>
        </span>
      {/each}
    </div>
    <ul>
      {#each pack.skills as skill (skill.id)}
        <li class="grid grid-cols-[minmax(0,1fr)_repeat(4,76px)] items-center border-b border-line px-5 py-3 transition-colors last:border-b-0 hover:bg-surface-2/40 {skill.installed ? '' : 'opacity-70'}">
          <div class="min-w-0 pr-4">
            <p class="flex items-center gap-2 text-[13px] font-medium">
              <span class="truncate" title={skill.id}>{skillTitle(skill.name)}</span>
              {#if !skill.installed}<Badge tone="warning">Not installed</Badge>{/if}
            </p>
            {#if skill.description}
              <p class="mt-0.5 line-clamp-2 text-[12px] leading-relaxed text-muted" title={skill.description}>{skill.description}</p>
            {:else if !skill.installed}
              <p class="mt-0.5 text-[12px] text-muted">Chosen, but not on this computer, so no agent gets it.</p>
            {/if}
            {#if skill.whyOff}
              <p class="mt-1 flex items-start gap-1.5 text-[12px] leading-relaxed text-muted">
                <Info size={13} class="mt-0.5 shrink-0 text-warning" /><span><span class="font-medium text-text">Off by default:</span> {skill.whyOff}</span>
              </p>
            {/if}
          </div>
          {#each roles as role (role.id)}
            {@const on = isOn(form, role.id, skill.id)}
            <div class="flex justify-center">
              <Toggle
                label="{skillTitle(skill.name)} for {role.label}"
                checked={on}
                disabled={disabled || (!skill.installed && !on)}
                onchange={(next) => onchange(role.id, skill.id, next)}
              />
            </div>
          {/each}
        </li>
      {/each}
    </ul>
  {/if}
</section>
