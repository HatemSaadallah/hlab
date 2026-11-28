<script lang="ts">
  // The status bar along the bottom: the workflow's ETA, a usage-limit fallback with the
  // way back, unreadable settings, then what does the work, leads the project and checks
  // the work (each opens its popover), and Claude's usage limits on the right.
  import { ArrowRightLeft, Clock, TriangleAlert } from "@lucide/svelte";
  import { commands, type AgentBadge, type StatusBarView } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import { openSettings } from "$lib/shell/ui.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { toneText } from "$lib/ui/tone";
  import CheckerMenu from "./CheckerMenu.svelte";
  import EtaMenu from "./EtaMenu.svelte";
  import FooterMenu from "./FooterMenu.svelte";
  import { formatSpan, formatWhen } from "./format";
  import LeadMenu from "./LeadMenu.svelte";
  import { backendTone, checkerTone, etaTone } from "./tones";
  import UsageMeter from "./UsageMeter.svelte";
  import WorkMenu from "./WorkMenu.svelte";

  const bar = new Live(() => commands.statusBar());
  const refresh = () => void bar.refresh();
  let fallbackError = $state<string>();
  let endingFallback = $state(false);

  function badgeText(badge: AgentBadge): string {
    const model = badge.origin === "switching" ? `${badge.model} (switching…)` : badge.model;
    return `${badge.backendLabel} · ${model}`;
  }

  function etaText(view: StatusBarView): { value: string; detail: string | null } {
    const eta = view.eta!;
    if (eta.state === "unavailable") return { value: "unavailable", detail: null };
    if (eta.state === "done") return { value: "all substeps done", detail: null };
    const left = `${eta.atLeast ? "≥ " : ""}${formatSpan(eta.minutesLeft ?? 0)} left`;
    return { value: left, detail: eta.finishUnix ? `done ~${formatWhen(eta.finishUnix)}` : null };
  }

  async function endFallback() {
    endingFallback = true;
    fallbackError = await act(() => commands.endFallback());
    endingFallback = false;
    refresh();
  }
</script>

{#snippet warningIcon()}<TriangleAlert size={13} class="shrink-0 text-warning" aria-label="Warning" />{/snippet}

<div class="flex h-full min-w-0 items-center gap-0.5 overflow-hidden px-1.5" aria-label="Status bar">
  {#if bar.data === undefined}
    {#if bar.error}
      <span class="flex min-w-0 items-center gap-1.5 px-2 text-[12px] text-danger" title={bar.error}>
        <TriangleAlert size={13} class="shrink-0" /><span class="truncate">The status bar could not be read: {bar.error}</span>
      </span>
    {:else}
      {#each ["w-28", "w-36", "w-32", "w-40"] as width (width)}<Skeleton class="mx-1 h-3 {width}" />{/each}
    {/if}
  {:else if !bar.data.hasProject}
    <span class="px-2 text-[12px] text-faint">No project open. Agent and checker settings appear here once one is.</span>
  {:else}
    {@const view = bar.data}
    {#if view.eta}
      {@const eta = etaText(view)}
      {@const tone = etaTone(view.eta)}
      <FooterMenu
        name="ETA"
        value={eta.value}
        detail={view.fallback ? null : eta.detail}
        detailAlways
        {tone}
        highlight={view.eta.needsAttention}
        title="Workflow ETA"
        subtitle="When the approved workflow should be done"
        width="w-[480px]"
      >
        {#snippet icon()}<Clock size={13} class="shrink-0 {view.eta?.needsAttention ? '' : toneText[tone]}" />{/snippet}
        <EtaMenu />
      </FooterMenu>
      <span class="mx-1 h-3.5 w-px shrink-0 bg-line"></span>
    {/if}

    {#if view.fallback}
      <span class="flex h-6 min-w-0 shrink items-center gap-1.5 rounded-md bg-warning/12 pr-0.5 pl-2 text-[12px] text-warning">
        <ArrowRightLeft size={13} class="shrink-0" />
        <span class="min-w-0 truncate" title={fallbackError ?? view.fallback.text}>{fallbackError ?? view.fallback.text}</span>
        <button
          type="button"
          class="h-5 shrink-0 rounded px-1.5 font-medium text-text hover:bg-warning/20 disabled:opacity-50"
          disabled={endingFallback}
          onclick={endFallback}
        >
          Back to {view.fallback.backTo}
        </button>
      </span>
    {/if}

    {#if view.settingsError}
      <button
        type="button"
        class="flex h-6 min-w-0 shrink items-center gap-1.5 rounded-md bg-danger/12 px-2 text-[12px] text-danger hover:bg-danger/20"
        title="The project settings could not be read: {view.settingsError}"
        onclick={() => openSettings("project")}
      >
        <TriangleAlert size={13} class="shrink-0" />
        <span class="truncate">Settings unreadable</span>
        <span class="shrink-0 font-medium text-text">Fix…</span>
      </button>
    {/if}

    <FooterMenu
      name="Work"
      value={view.work.runningSummary ?? badgeText(view.work.badge)}
      detail={view.work.detail}
      tone={backendTone[view.work.badge.backend]}
      pulse={view.work.badge.origin === "running"}
      title="Work agents"
      subtitle={view.work.scope === "all substeps" ? "All substeps" : `Selected: ${view.work.scope}`}
    >
      <WorkMenu onchanged={refresh} />
    </FooterMenu>

    <FooterMenu
      name="Lead"
      value={badgeText(view.lead)}
      tone={backendTone[view.lead.backend]}
      pulse={view.lead.origin === "running"}
      title="Project lead"
      subtitle="Plans with you in the chat and hands work to substeps"
      width="w-[400px]"
    >
      <LeadMenu onchanged={refresh} />
    </FooterMenu>

    <FooterMenu
      name="Checker"
      value={view.checker.label}
      detail={view.checker.warning ? "model not verified" : view.checker.detail}
      tone={view.checker.enabled && view.checker.backend ? checkerTone[view.checker.backend] : "neutral"}
      icon={view.checker.warning ? warningIcon : undefined}
      title="Independent checker"
      subtitle="Reviews each substep before it counts as done"
    >
      <CheckerMenu onchanged={refresh} />
    </FooterMenu>

    <span class="min-w-2 flex-1"></span>
    {#if view.usage}<UsageMeter usage={view.usage} />{/if}
  {/if}
</div>
