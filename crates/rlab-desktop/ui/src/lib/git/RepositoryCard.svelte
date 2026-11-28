<script lang="ts">
  // The connected repository: its name and page, the branch, how far it is from the
  // remote, Sync (pull, then push) and the menu with the rest.
  import { ArrowDown, ArrowUp, Cloud, Copy, Download, Ellipsis, ExternalLink, Link, RefreshCw, Trash2, Upload } from "@lucide/svelte";
  import { DropdownMenu } from "bits-ui";
  import { slide } from "svelte/transition";
  import { commands, type Busy, type RemoteView, type RepoView } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import { copy, gitUi, openPage, run } from "./actions.svelte";
  import BranchChip from "./BranchChip.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";

  let { repo, remote, busy, working, onchanged }: { repo: RepoView; remote: RemoteView; busy: Busy | null; working: boolean; onchanged: () => void } =
    $props();

  let editing = $state(false);
  let url = $state("");
  let confirmRemove = $state(false);
  const syncing = $derived(busy?.action === "sync" || busy?.action === "commit-and-sync" || gitUi.pending === "sync");
  const published = $derived(repo.upstream !== null);

  async function act(key: string, call: () => ReturnType<typeof commands.gitSync>) {
    await run(key, call);
    onchanged();
  }

  function startEditing() {
    url = remote.url;
    editing = true;
  }

  async function saveRemote() {
    if (await run("remote", () => commands.gitChangeRemote(url))) editing = false;
    onchanged();
  }

  function onRemoteKey(event: KeyboardEvent) {
    if (event.key === "Enter") void saveRemote();
    if (event.key === "Escape") editing = false;
  }

  const item =
    "flex h-8 cursor-default items-center gap-2.5 rounded-md px-2.5 text-[13px] outline-none select-none data-highlighted:bg-surface-3 data-disabled:opacity-45";
</script>

<section class="rounded-panel border border-line bg-surface shadow-panel" aria-label="Repository">
  <div class="flex flex-wrap items-center gap-x-3 gap-y-2.5 px-4 py-3.5">
    <div class="grid size-9 shrink-0 place-items-center rounded-lg bg-accent/12 text-accent"><Cloud size={18} /></div>
    <div class="min-w-0 flex-1">
      <div class="flex items-center gap-2">
        <h2 class="truncate text-[14px] font-semibold" title={remote.url}>{remote.slug ?? remote.url}</h2>
        {#if remote.webUrl}
          <button
            type="button"
            class="inline-flex shrink-0 items-center gap-1 rounded text-[12px] text-accent hover:underline"
            onclick={() => openPage(remote.webUrl!)}
          >
            Open on GitHub <ExternalLink size={12} />
          </button>
        {/if}
      </div>
      <p class="selectable truncate font-mono text-[11.5px] text-faint" title={remote.url}>{remote.url}</p>
    </div>

    <div class="flex shrink-0 items-center gap-2">
      <BranchChip branch={repo.branch} />
      {#if published}
        <span class="flex items-center gap-2 rounded-md bg-surface-2 px-2 py-1 text-[12px] text-muted tabular-nums" title="Commits to push, and to pull">
          <span class="flex items-center gap-0.5 {repo.ahead > 0 ? 'text-text' : ''}"><ArrowUp size={12} />{repo.ahead}</span>
          <span class="flex items-center gap-0.5 {repo.behind > 0 ? 'text-text' : ''}"><ArrowDown size={12} />{repo.behind}</span>
        </span>
      {/if}
      <Button variant="primary" disabled={working} busy={syncing} onclick={() => act("sync", () => commands.gitSync())}>
        {#if !syncing}{#if published}<RefreshCw size={14} />{:else}<Upload size={14} />{/if}{/if}
        {published ? "Sync" : "Publish branch"}
      </Button>
      <DropdownMenu.Root>
        <DropdownMenu.Trigger
          disabled={working}
          aria-label="More git actions"
          class="grid size-8.5 place-items-center rounded-lg border border-line bg-surface-2 text-muted hover:bg-surface-3 hover:text-text disabled:opacity-45"
        >
          <Ellipsis size={16} />
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content align="end" sideOffset={6} class="z-50 w-56 rounded-lg border border-line bg-surface-2 p-1 shadow-panel">
            <DropdownMenu.Item class={item} onSelect={() => act("pull", () => commands.gitPull())}><Download size={14} class="text-muted" />Pull</DropdownMenu.Item>
            <DropdownMenu.Item class={item} onSelect={() => act("push", () => commands.gitPush())}><Upload size={14} class="text-muted" />Push</DropdownMenu.Item>
            <DropdownMenu.Item class={item} onSelect={() => act("fetch", () => commands.gitFetch())}><RefreshCw size={14} class="text-muted" />Fetch</DropdownMenu.Item>
            <DropdownMenu.Separator class="my-1 h-px bg-line" />
            <DropdownMenu.Item class={item} onSelect={startEditing}><Link size={14} class="text-muted" />Change remote…</DropdownMenu.Item>
            <DropdownMenu.Item class={item} onSelect={() => copy(remote.url, "the remote URL")}><Copy size={14} class="text-muted" />Copy remote URL</DropdownMenu.Item>
            {#if remote.webUrl}
              <DropdownMenu.Item class={item} onSelect={() => openPage(remote.webUrl!)}><ExternalLink size={14} class="text-muted" />Open on GitHub</DropdownMenu.Item>
            {/if}
            <DropdownMenu.Separator class="my-1 h-px bg-line" />
            <DropdownMenu.Item class="{item} text-danger" onSelect={() => (confirmRemove = true)}><Trash2 size={14} />Remove remote…</DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
    </div>
  </div>

  {#if busy}
    <div class="relative h-0.5 overflow-hidden bg-surface-3" aria-hidden="true">
      <span class="absolute inset-y-0 w-1/3 animate-[git-progress_1.1s_ease-in-out_infinite] rounded-full bg-accent"></span>
    </div>
  {/if}

  {#if busy || repo.syncNote}
    <div class="flex items-center gap-2 border-t border-line px-4 py-2 text-[12.5px] {busy ? 'text-muted' : 'text-warning'}" role="status">
      {busy ? busy.label : repo.syncNote}
    </div>
  {/if}

  {#if editing}
    <div transition:slide={{ duration: 150 }} class="flex items-center gap-2 border-t border-line px-4 py-3">
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:value={url}
        onkeydown={onRemoteKey}
        autofocus
        aria-label="Remote URL"
        placeholder="git@github.com:you/project.git"
        class="h-8.5 min-w-0 flex-1 rounded-lg border border-line bg-surface-2 px-3 font-mono text-[12.5px] outline-none focus:border-accent/60"
      />
      <Button variant="primary" disabled={working} busy={gitUi.pending === "remote"} onclick={saveRemote}>Save</Button>
      <Button variant="ghost" onclick={() => (editing = false)}>Cancel</Button>
    </div>
  {/if}
</section>

<ConfirmDialog
  bind:open={confirmRemove}
  title="Remove the remote?"
  detail={`This project will no longer be connected to ${remote.slug ?? remote.url}. Your commits stay on this computer and on the remote; you can connect it again later.`}
  confirm="Remove remote"
  onconfirm={() => act("remove-remote", () => commands.gitRemoveRemote())}
/>
