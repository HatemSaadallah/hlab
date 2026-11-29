<script lang="ts">
  // The window: top bar, [board | inspector | chat], status bar, and overlays. Each slot
  // is one area's component (docs/desktop-port.md); this file only places them.
  import { MessageSquare, PanelLeftOpen } from "@lucide/svelte";
  import Board from "$lib/board/Board.svelte";
  import ChatPanel from "$lib/chat/ChatPanel.svelte";
  import ResumeBanner from "$lib/create/ResumeBanner.svelte";
  import QuestionPopup from "$lib/feed/QuestionPopup.svelte";
  import Inspector from "$lib/inspector/Inspector.svelte";
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import ErrorBar from "$lib/shell/ErrorBar.svelte";
  import TopBar from "$lib/shell/TopBar.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import StatusBar from "$lib/status/StatusBar.svelte";
  import Lazy from "$lib/ui/Lazy.svelte";

  // The settings dialog loads the first time it opens, then stays loaded.
  let settingsWanted = $state(false);
  $effect(() => {
    if (ui.settingsOpen) settingsWanted = true;
  });
  const loadSettings = () => import("$lib/settings/SettingsDialog.svelte");
  const loadCreate = () => import("$lib/create/CreateOverlay.svelte");

  const overview = new Live(() => commands.overview());
</script>

<div class="grid h-full w-full grid-cols-[minmax(0,1fr)] grid-rows-[44px_auto_1fr_28px] overflow-hidden bg-bg">
  <TopBar overview={overview.data} />
  <div class="min-w-0">
    <ResumeBanner />
    <ErrorBar error={overview.data?.error} />
  </div>
  <div class="relative flex min-h-0 min-w-0 overflow-hidden">
    {#if ui.create !== "closed"}
      <Lazy load={loadCreate} quiet />
    {:else}
      {#if ui.boardOpen}
        <aside class="w-[296px] shrink-0 overflow-hidden border-r border-line bg-surface"><Board /></aside>
      {:else}
        <div class="flex w-9 shrink-0 flex-col items-center border-r border-line bg-surface py-2">
          <button
            type="button"
            class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text"
            onclick={() => (ui.boardOpen = true)}
            title="Show workflow"
            aria-label="Show workflow"
          >
            <PanelLeftOpen size={15} />
          </button>
        </div>
      {/if}
      <main class="min-w-0 flex-1 overflow-hidden"><Inspector /></main>
      {#if ui.chatOpen}
        <aside class="w-[min(440px,32%)] min-w-0 shrink-0 overflow-hidden border-l border-line bg-surface"><ChatPanel /></aside>
      {:else}
        <div class="flex w-9 shrink-0 flex-col items-center border-l border-line bg-surface py-2">
          <button
            type="button"
            class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text"
            onclick={() => (ui.chatOpen = true)}
            title="Show project chat"
            aria-label="Show project chat"
          >
            <MessageSquare size={15} />
          </button>
        </div>
      {/if}
    {/if}
  </div>
  <footer class="min-w-0 overflow-hidden border-t border-line bg-surface"><StatusBar /></footer>
</div>

<QuestionPopup />
{#if settingsWanted}<Lazy load={loadSettings} quiet />{/if}
