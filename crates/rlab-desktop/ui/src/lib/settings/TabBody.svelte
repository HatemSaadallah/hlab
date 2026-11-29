<script lang="ts">
  // The open tab's content, or the dialog's loading and error states.
  import { CircleAlert, TriangleAlert } from "@lucide/svelte";
  import type { SettingsTab } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import type { SettingsSession } from "./session.svelte";
  import AgentTab from "./tabs/AgentTab.svelte";
  import AppearanceTab from "./tabs/AppearanceTab.svelte";
  import CheckerTab from "./tabs/CheckerTab.svelte";
  import McpTab from "./tabs/McpTab.svelte";
  import ProjectTab from "./tabs/ProjectTab.svelte";
  import SkillsTab from "./tabs/SkillsTab.svelte";
  import TargetsTab from "./tabs/TargetsTab.svelte";
  import UpdatesTab from "$lib/updates/UpdatesTab.svelte";

  let { session, tab }: { session: SettingsSession | undefined; tab: SettingsTab } = $props();
  const view = $derived(session?.view);
  // Problems the tabs do not already explain in place.
  const problems = $derived(
    (view?.problems ?? []).filter((problem) => problem !== view?.agent.locked && problem !== view?.checker?.problem),
  );
</script>

{#if tab === "appearance"}
  <AppearanceTab />
{:else if tab === "updates"}
  <UpdatesTab />
{:else if session?.loadError}
  <div class="rounded-panel border border-line">
    <EmptyState icon={CircleAlert} title="Settings could not be read" detail={session.loadError}>
      <Button variant="secondary" onclick={() => session.load()}>Try again</Button>
    </EmptyState>
  </div>
{:else if !session || !view || !session.drafts}
  <div class="space-y-4" aria-busy="true">
    <Skeleton class="h-28 w-full" />
    <Skeleton class="h-44 w-full" />
    <Skeleton class="h-32 w-full" />
  </div>
{:else}
  {#if problems.length > 0}
    <div class="mb-4 space-y-1 rounded-panel border border-warning/30 bg-warning/10 px-4 py-3 text-[12.5px]" role="status">
      {#each problems as problem (problem)}
        <p class="selectable flex items-start gap-2 text-warning"><TriangleAlert size={14} class="mt-0.5 shrink-0" />{problem}</p>
      {/each}
    </div>
  {/if}
  {#if tab === "agent"}<AgentTab {session} {view} />
  {:else if tab === "checker"}<CheckerTab {session} {view} />
  {:else if tab === "skills"}<SkillsTab {session} {view} />
  {:else if tab === "mcp"}<McpTab {session} {view} />
  {:else if tab === "project"}<ProjectTab {session} {view} />
  {:else}<TargetsTab {session} {view} />{/if}
{/if}
