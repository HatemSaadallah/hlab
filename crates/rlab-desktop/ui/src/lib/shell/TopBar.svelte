<script lang="ts">
  import { Command, Moon, Plus, Settings, Sun } from "@lucide/svelte";
  import ActivityButton from "$lib/chat/ActivityButton.svelte";
  import { createUi } from "$lib/create/state.svelte";
  import type { Overview } from "$lib/ipc/bindings";
  import RlabLogo from "$lib/ui/RlabLogo.svelte";
  import UpdateBadge from "$lib/updates/UpdateBadge.svelte";
  import { theme, toggleTheme } from "./theme.svelte";
  import { openSettings, ui } from "./ui.svelte";

  let { overview }: { overview: Overview | undefined } = $props();
</script>

<header class="flex min-w-0 items-center gap-3 overflow-hidden border-b border-line bg-surface px-3" data-tauri-drag-region>
  <div class="flex items-center gap-2">
    <RlabLogo class="size-6 shrink-0" />
    <span class="text-[13px] font-semibold tracking-tight">Assay</span>
  </div>
  <span class="text-faint">/</span>
  <span class="truncate text-[13px] font-medium" title={overview?.root}>{overview?.name ?? "…"}</span>
  {#if overview?.hasProject}
    <button
      type="button"
      class="inline-flex h-7 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 text-[12px] font-medium text-text hover:border-line-strong hover:bg-surface-3"
      onclick={() => (ui.create = "prompt")}
    >
      <Plus size={13} />
      <span>Plan from prompt</span>
    </button>
  {/if}
  <div class="flex-1" data-tauri-drag-region></div>
  <UpdateBadge />
  <ActivityButton />
  <button
    type="button"
    class="inline-flex h-7 items-center gap-1 rounded-md px-2 text-[12px] text-muted hover:bg-surface-2 hover:text-text"
    onclick={() => (createUi.paletteOpen = true)}
    title="Command palette (Ctrl+K)"
    aria-label="Command palette"
  >
    <Command size={13} />
    <span class="hidden sm:inline">Ctrl+K</span>
  </button>
  <button
    type="button"
    class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text"
    onclick={toggleTheme}
    aria-label={theme.current === "dark" ? "Use light theme" : "Use dark theme"}
  >
    {#if theme.current === "dark"}<Sun size={15} />{:else}<Moon size={15} />{/if}
  </button>
  <button type="button" class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-text" onclick={() => openSettings()} aria-label="Settings">
    <Settings size={15} />
  </button>
</header>
