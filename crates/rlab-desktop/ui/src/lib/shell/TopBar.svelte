<script lang="ts">
  import { FlaskConical, Moon, Settings, Sun } from "@lucide/svelte";
  import ActivityButton from "$lib/chat/ActivityButton.svelte";
  import type { Overview } from "$lib/ipc/bindings";
  import { theme, toggleTheme } from "./theme.svelte";
  import { openSettings } from "./ui.svelte";

  let { overview }: { overview: Overview | undefined } = $props();
</script>

<header class="flex items-center gap-3 border-b border-line bg-surface px-3" data-tauri-drag-region>
  <div class="flex items-center gap-2">
    <div class="grid size-6 place-items-center rounded-md bg-accent/15 text-accent"><FlaskConical size={14} /></div>
    <span class="text-[13px] font-semibold tracking-tight">rlab</span>
  </div>
  <span class="text-faint">/</span>
  <span class="truncate text-[13px] font-medium" title={overview?.root}>{overview?.name ?? "…"}</span>
  <div class="flex-1" data-tauri-drag-region></div>
  <ActivityButton />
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
