<script lang="ts">
  // The backend and model of the agent a message box talks to, shown next to Send and
  // changeable there: the same Lead or Work menu as the status bar, opening above the box,
  // so a change made in either place shows in both.
  import { commands, type AgentBadge } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import FooterMenu from "./FooterMenu.svelte";
  import LeadMenu from "./LeadMenu.svelte";
  import { backendTone } from "./tones";
  import WorkMenu from "./WorkMenu.svelte";

  /** `lead`: the project chat; `work`: the selected substep's agent. */
  let { role }: { role: "lead" | "work" } = $props();

  const bar = new Live(() => commands.statusBar());
  const refresh = () => void bar.refresh();

  function label(badge: AgentBadge): string {
    return badge.origin === "switching" ? `${badge.model} (switching…)` : `${badge.backendLabel} · ${badge.model}`;
  }
</script>

{#if bar.data}
  {@const badge = role === "lead" ? bar.data.lead : bar.data.work.badge}
  <FooterMenu
    name="Model"
    value={label(badge)}
    tone={backendTone[badge.backend]}
    pulse={badge.origin === "running"}
    title={role === "lead" ? "Project lead" : "This substep's agent"}
    subtitle={role === "lead" ? "The backend and model the lead runs on" : "The backend and model this substep runs on"}
    width="w-[400px]"
  >
    {#if role === "lead"}<LeadMenu onchanged={refresh} />{:else}<WorkMenu onchanged={refresh} />{/if}
  </FooterMenu>
{/if}
