<script lang="ts">
  // App.svelte's layout with the plan review in the centre column.
  import Board from "$lib/board/Board.svelte";
  import ChatPanel from "$lib/chat/ChatPanel.svelte";
  import PlanReview from "$lib/create/PlanReview.svelte";
  import ResumeBanner from "$lib/create/ResumeBanner.svelte";
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import TopBar from "$lib/shell/TopBar.svelte";
  import StatusBar from "$lib/status/StatusBar.svelte";

  const overview = new Live(() => commands.overview());
</script>

<div class="grid h-full grid-cols-[minmax(0,1fr)] grid-rows-[44px_auto_1fr_28px] bg-bg">
  <TopBar overview={overview.data} />
  <div><ResumeBanner /></div>
  <div class="relative flex min-h-0">
    <aside class="w-[296px] shrink-0 border-r border-line bg-surface"><Board /></aside>
    <main class="min-w-0 flex-1"><PlanReview plannerId="f0014-reproduce-lpl-on-stl-10" /></main>
    <aside class="w-[min(440px,32%)] shrink-0 border-l border-line bg-surface"><ChatPanel /></aside>
  </div>
  <footer class="border-t border-line bg-surface"><StatusBar /></footer>
</div>
