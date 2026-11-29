<script lang="ts">
  // The Settings dialog, and the window-wide appearance and text-size shortcuts. Each tab
  // keeps its edits until saved; closing with unsaved edits asks first.
  import { Bot, FolderCog, Palette, Plug, RefreshCw, Server, Settings, ShieldCheck, WandSparkles, X } from "@lucide/svelte";
  import { Dialog, Tabs } from "bits-ui";
  import { untrack, type Component } from "svelte";
  import { openSettings, ui, type SettingsTab } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import { startAppearance, textSizeShortcut } from "./appearance.svelte";
  import { listNames } from "./format";
  import Confirm from "./parts/Confirm.svelte";
  import { sectionTab, SettingsSession, tabNames, type SectionId } from "./session.svelte";
  import TabBody from "./TabBody.svelte";

  const tabs: { id: SettingsTab; icon: Component; detail: string }[] = [
    { id: "agent", icon: Bot, detail: "Project defaults live in .rlab/rlab.toml; your API-key helper stays in ~/.config/rlab." },
    { id: "checker", icon: ShieldCheck, detail: "How each substep's work is checked before it counts as done." },
    { id: "skills", icon: WandSparkles, detail: "Which skills the lead, the planner, substep agents and the checker get in this project." },
    { id: "mcp", icon: Plug, detail: "Extra tools for Claude Code sessions." },
    { id: "project", icon: FolderCog, detail: "This project's name and its full config file." },
    { id: "targets", icon: Server, detail: "Where runs can go: clusters, servers and this computer." },
    { id: "appearance", icon: Palette, detail: "Colours, text size and spacing for every Assay window." },
    { id: "updates", icon: RefreshCw, detail: "New versions of rlab: when to look for them and how they install." },
  ];

  let session = $state<SettingsSession>();
  let confirmOpen = $state(false);
  let scroller = $state<HTMLDivElement | null>(null);
  const current = $derived(tabs.find((tab) => tab.id === ui.settingsTab) ?? tabs[0]!);
  const dirtyTabs = $derived(session?.dirtyTabs() ?? []);

  $effect(() => {
    void ui.settingsTab;
    scroller?.scrollTo({ top: 0 });
  });

  $effect(() => {
    let stop: (() => void) | undefined;
    void startAppearance().then((unwatch) => (stop = unwatch));
    return () => stop?.();
  });

  // A fresh read every time the dialog opens; edits from a discarded opening are gone.
  $effect(() => {
    const open = ui.settingsOpen;
    untrack(() => {
      if (!open) {
        session = undefined;
        return;
      }
      const opened = new SettingsSession();
      session = opened;
      void opened.load();
    });
  });

  function requestClose() {
    if (dirtyTabs.length > 0) confirmOpen = true;
    else ui.settingsOpen = false;
  }

  async function saveTab() {
    if (!session) return;
    const ids = (Object.keys(sectionTab) as SectionId[]).filter((id) => sectionTab[id] === ui.settingsTab && session!.dirty(id));
    for (const id of ids) await session.save(id);
  }

  function onkeydown(event: KeyboardEvent) {
    if (textSizeShortcut(event)) return;
    const mod = event.ctrlKey || event.metaKey;
    if (mod && event.key === ",") {
      event.preventDefault();
      openSettings(ui.settingsOpen ? ui.settingsTab : "agent");
    } else if (mod && event.key.toLowerCase() === "s" && ui.settingsOpen) {
      event.preventDefault();
      void saveTab();
    }
  }
</script>

<svelte:window {onkeydown} />

<Dialog.Root bind:open={() => ui.settingsOpen, (open) => (open ? (ui.settingsOpen = true) : requestClose())}>
  <Dialog.Portal>
    <Dialog.Overlay class="settings-fade fixed inset-0 z-40 bg-bg/70 backdrop-blur-[3px]" />
    <Dialog.Content
      class="settings-pop fixed top-1/2 left-1/2 z-50 flex h-[min(780px,calc(100vh-48px))] w-[min(1080px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-panel border border-line-strong bg-bg shadow-panel"
    >
      <header class="flex items-center gap-3 border-b border-line bg-surface px-5 py-3.5">
        <div class="grid size-8 place-items-center rounded-lg bg-accent/15 text-accent"><Settings size={16} /></div>
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-[15px] font-semibold tracking-tight">Settings</Dialog.Title>
          <Dialog.Description class="truncate text-[12px] text-muted" title={session?.view?.project?.root}>
            {session?.view?.project ? session.view.project.name : "No research project open; personal settings only"}
          </Dialog.Description>
        </div>
        <button type="button" class="grid size-8 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text" aria-label="Close settings" onclick={requestClose}>
          <X size={16} />
        </button>
      </header>

      <Tabs.Root bind:value={() => ui.settingsTab, (tab) => (ui.settingsTab = tab as SettingsTab)} orientation="vertical" class="flex min-h-0 flex-1">
        <Tabs.List aria-label="Settings sections" class="flex w-52 shrink-0 flex-col gap-0.5 border-r border-line bg-surface p-2.5">
          {#each tabs as tab (tab.id)}
            <Tabs.Trigger
              value={tab.id}
              class="group flex h-9 items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] font-medium text-muted transition-colors hover:bg-surface-2 hover:text-text data-[state=active]:bg-surface-3 data-[state=active]:text-text"
            >
              <tab.icon size={15} class="shrink-0 group-data-[state=active]:text-accent" />
              <span class="min-w-0 flex-1 truncate">{tabNames[tab.id]}</span>
              {#if dirtyTabs.includes(tab.id)}<span class="size-1.5 rounded-full bg-warning" title="Unsaved changes"></span>{/if}
            </Tabs.Trigger>
          {/each}
        </Tabs.List>

        <Tabs.Content value={current.id} class="min-h-0 flex-1 overflow-hidden outline-none">
          <div bind:this={scroller} class="h-full overflow-y-auto">
            <div class="mx-auto max-w-[780px] px-7 pt-6 pb-8">
              <div class="mb-5">
                <h2 class="text-[17px] font-semibold tracking-tight">{tabNames[current.id]}</h2>
                <p class="mt-0.5 text-[12.5px] text-muted">{current.detail}</p>
              </div>
              <TabBody {session} tab={current.id} />
            </div>
          </div>
        </Tabs.Content>
      </Tabs.Root>

      <footer class="flex items-center gap-4 border-t border-line bg-surface px-5 py-2.5 text-[12px] text-faint">
        <span><kbd class="font-sans text-muted">Esc</kbd> closes</span>
        <span><kbd class="font-sans text-muted">Ctrl+S</kbd> saves this tab</span>
        <span><kbd class="font-sans text-muted">Ctrl+=</kbd> / <kbd class="font-sans text-muted">Ctrl+-</kbd> text size</span>
        <span class="flex-1"></span>
        <Button variant="secondary" onclick={requestClose}>Done</Button>
      </footer>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<Confirm
  bind:open={confirmOpen}
  title="Discard unsaved changes?"
  detail="You have unsaved changes in {listNames(dirtyTabs.map((tab) => tabNames[tab]))}. Closing now drops them."
  confirmLabel="Discard and close"
  cancelLabel="Keep editing"
  onconfirm={() => (ui.settingsOpen = false)}
/>
