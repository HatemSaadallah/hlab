<script lang="ts">
  // Ctrl+K: every app-wide action, searchable, with its shortcut.
  import {
    Ban,
    BookOpen,
    CircleStop,
    FolderOpen,
    FolderPlus,
    Info,
    LogOut,
    Palette,
    Play,
    Search,
    Settings,
    Sparkles,
  } from "@lucide/svelte";
  import { Command, Dialog } from "bits-ui";
  import type { Component } from "svelte";
  import type { CreateStatus } from "$lib/ipc/bindings";
  import { ACTIONS, GROUP_ORDER, type AppAction } from "./actions";
  import Keys from "./Keys.svelte";
  import { createUi } from "./state.svelte";

  let { status, run }: { status: CreateStatus | undefined; run: (action: AppAction) => void } = $props();

  const icons: Record<AppAction, Component> = {
    "new-plan": Sparkles,
    "decision-log": BookOpen,
    "abandon-workflow": Ban,
    "resume-all": Play,
    "stop-all": CircleStop,
    "new-project": FolderPlus,
    "open-project": FolderOpen,
    settings: Settings,
    quit: LogOut,
    appearance: Palette,
    about: Info,
    "command-palette": Search,
  };

  const groups = GROUP_ORDER.map((group) => ({ group, actions: ACTIONS.filter((action) => action.group === group) }));

  function unavailable(id: AppAction, needsProject: boolean | undefined): string | undefined {
    if (needsProject && !status?.hasProject) return "Needs an open project";
    if (id === "abandon-workflow" && !status?.workflow) return "No workflow running";
    if (id === "stop-all" && !status?.liveAgents) return "No agents running";
    return undefined;
  }

  function choose(action: AppAction) {
    createUi.paletteOpen = false;
    run(action);
  }
</script>

<Dialog.Root bind:open={createUi.paletteOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-50 bg-black/40" />
    <Dialog.Content
      class="fixed top-[14vh] left-1/2 z-50 w-[min(560px,calc(100vw-32px))] -translate-x-1/2 overflow-hidden rounded-panel border border-line-strong bg-surface shadow-panel outline-none"
      aria-label="Command palette"
    >
      <Dialog.Title class="sr-only">Command palette</Dialog.Title>
      <Command.Root loop class="flex flex-col">
        <label class="flex items-center gap-2.5 border-b border-line px-4 transition-[border-color] focus-within:border-accent/50">
          <Search size={15} class="text-faint" />
          <Command.Input placeholder="Type a command" class="h-12 min-w-0 flex-1 bg-transparent text-[14px] outline-none placeholder:text-faint focus-visible:outline-none!" />
          <Keys keys={["Esc"]} />
        </label>
        <Command.List class="max-h-[min(420px,60vh)] overflow-y-auto p-1.5">
          <Command.Viewport>
            <Command.Empty class="px-3 py-8 text-center text-[13px] text-muted">No command matches.</Command.Empty>
            {#each groups as { group, actions } (group)}
              <Command.Group value={group}>
                <Command.GroupHeading class="px-2.5 pt-2.5 pb-1 text-[11px] font-semibold tracking-wide text-faint uppercase">{group}</Command.GroupHeading>
                <Command.GroupItems>
                  {#each actions as action (action.id)}
                    {@const Icon = icons[action.id]}
                    {@const reason = unavailable(action.id, action.needsProject)}
                    <Command.Item
                      value={action.label}
                      keywords={action.keywords}
                      disabled={reason !== undefined}
                      onSelect={() => choose(action.id)}
                      class="flex h-9 cursor-default items-center gap-3 rounded-md px-2.5 text-[13px] data-disabled:opacity-45 data-selected:bg-surface-3"
                    >
                      <Icon size={15} class="shrink-0 text-muted" />
                      <span class="min-w-0 flex-1 truncate">{action.label}</span>
                      {#if reason}
                        <span class="text-[11.5px] text-faint">{reason}</span>
                      {:else if action.keys}
                        <Keys keys={action.keys} />
                      {/if}
                    </Command.Item>
                  {/each}
                </Command.GroupItems>
              </Command.Group>
            {/each}
          </Command.Viewport>
        </Command.List>
      </Command.Root>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
