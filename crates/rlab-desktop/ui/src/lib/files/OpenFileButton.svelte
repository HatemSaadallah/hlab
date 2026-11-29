<script lang="ts">
  // "Open in VS Code ▾": opens a file with the preferred app; the menu offers the other
  // installed editors, the default app, the folder, and copying the path.
  import { ChevronDown, Copy, ExternalLink, FolderOpen } from "@lucide/svelte";
  import { DropdownMenu } from "bits-ui";
  import { onMount } from "svelte";
  import { copy } from "$lib/compute/actions";
  import type { OpenWith } from "$lib/ipc/bindings";
  import { loadOpeners, openFile, openerLabel, openers } from "./openers.svelte";

  let { path, small = false }: { path: string; small?: boolean } = $props();
  let error = $state<string>();

  onMount(() => void loadOpeners());

  const fallback: OpenWith[] = ["default-app", "folder"];
  const preferred = $derived(openers.value?.preferred ?? "default-app");
  const label = $derived(preferred === "folder" ? openerLabel.folder : `Open in ${openerLabel[preferred]}`);
  const item =
    "flex h-8 cursor-default items-center gap-2.5 rounded-md px-2.5 text-[13px] outline-none select-none data-highlighted:bg-surface-3";

  async function open(how: OpenWith) {
    error = await openFile(path, how);
  }
</script>

<span class="inline-flex items-center">
  <span class="inline-flex overflow-hidden rounded-md border border-line-strong bg-surface-3 {small ? 'h-6' : 'h-7'}">
    <button
      type="button"
      class="inline-flex items-center gap-1.5 px-2 text-[12px] font-medium hover:bg-surface-2"
      title="{label}: {path}"
      onclick={(event) => {
        event.stopPropagation();
        void open(preferred);
      }}
    >
      <ExternalLink size={12} class="text-muted" />{small ? "" : label}
      {#if small}<span class="sr-only">{label}</span>{/if}
    </button>
    <DropdownMenu.Root>
      <DropdownMenu.Trigger
        aria-label="Other ways to open {path}"
        class="grid w-6 place-items-center border-l border-line-strong text-muted hover:bg-surface-2 hover:text-text"
        onclick={(event: MouseEvent) => event.stopPropagation()}
      >
        <ChevronDown size={12} />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content align="end" sideOffset={6} class="z-50 w-52 rounded-lg border border-line bg-surface-2 p-1 shadow-panel">
          {#each openers.value?.available ?? fallback as how (how)}
            <DropdownMenu.Item class={item} onSelect={() => open(how)}>
              {#if how === "folder"}<FolderOpen size={14} class="text-muted" />{:else}<ExternalLink size={14} class="text-muted" />{/if}
              <span class="flex-1">{openerLabel[how]}</span>
              {#if how === preferred && how !== "folder"}<span class="text-[11.5px] text-faint">default</span>{/if}
            </DropdownMenu.Item>
          {/each}
          <DropdownMenu.Separator class="my-1 h-px bg-line" />
          <DropdownMenu.Item class={item} onSelect={async () => (error = await copy(path))}>
            <Copy size={14} class="text-muted" />Copy path
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  </span>
  {#if error}<span role="alert" class="ml-2 max-w-64 truncate text-[11.5px] text-danger" title={error}>{error}</span>{/if}
</span>
