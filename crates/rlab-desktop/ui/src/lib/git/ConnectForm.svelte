<script lang="ts">
  // Pick one of the researcher's GitHub repositories, or paste any git URL.
  import { Globe, Lock, RefreshCw, Search } from "@lucide/svelte";
  import { onMount } from "svelte";
  import { commands, type RepoChoice } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { gitUi, run } from "./actions.svelte";

  let { working, onchanged }: { working: boolean; onchanged: () => void } = $props();

  let repos = $state<RepoChoice[]>();
  let error = $state<string>();
  let filter = $state("");
  let url = $state("");
  const shown = $derived((repos ?? []).filter((repo) => repo.nameWithOwner.toLowerCase().includes(filter.trim().toLowerCase())));

  async function load() {
    repos = undefined;
    error = undefined;
    const result = await commands.gitRepositories();
    if (result.status === "ok") repos = result.data;
    else error = result.error;
  }

  onMount(() => void load());

  async function connect(remoteUrl: string) {
    if (working) return;
    await run("connect", () => commands.gitConnect(remoteUrl));
    onchanged();
  }
</script>

<div class="space-y-3">
  <div class="rounded-lg border border-line bg-surface">
    <label class="flex h-9 items-center gap-2 border-b border-line px-3">
      <Search size={13} class="text-faint" />
      <input bind:value={filter} aria-label="Find a repository" placeholder="Find one of your repositories" class="min-w-0 flex-1 bg-transparent text-[13px] outline-none placeholder:text-faint" />
      <button type="button" class="grid size-6 place-items-center rounded text-muted hover:bg-surface-3 hover:text-text" aria-label="List again" onclick={load}>
        <RefreshCw size={13} />
      </button>
    </label>
    <div class="max-h-56 overflow-y-auto p-1">
      {#if error}
        <p class="px-2.5 py-3 text-[12.5px] text-danger">{error}</p>
      {:else if !repos}
        <p class="sr-only">Listing your repositories…</p>
        {#each [0, 1, 2] as row (row)}<Skeleton class="m-1 h-8 w-[calc(100%-8px)]" />{/each}
      {:else if shown.length === 0}
        <p class="px-2.5 py-3 text-[12.5px] text-muted">{repos.length === 0 ? "Your GitHub account has no repositories yet. Publish this one instead." : `None of your repositories has “${filter}” in its name.`}</p>
      {:else}
        <ul aria-label="Your GitHub repositories">
          {#each shown as repo (repo.remoteUrl)}
            <li>
              <button
                type="button"
                disabled={working}
                class="flex h-8.5 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-[13px] hover:bg-surface-2 disabled:opacity-45"
                onclick={() => connect(repo.remoteUrl)}
              >
                {#if repo.isPrivate}<Lock size={13} class="text-faint" />{:else}<Globe size={13} class="text-faint" />{/if}
                <span class="min-w-0 flex-1 truncate">{repo.nameWithOwner}</span>
                <span class="text-[11.5px] text-faint">{repo.isPrivate ? "private" : "public"}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
  <div class="flex items-center gap-2">
    <input
      bind:value={url}
      onkeydown={(event) => event.key === "Enter" && connect(url)}
      aria-label="Repository URL"
      placeholder="…or paste a URL: git@github.com:you/project.git"
      class="h-8.5 min-w-0 flex-1 rounded-lg border border-line bg-surface px-3 font-mono text-[12.5px] outline-none placeholder:font-sans placeholder:text-faint focus:border-accent/60"
    />
    <Button variant="primary" disabled={working || !url.trim()} busy={gitUi.pending === "connect"} onclick={() => connect(url)}>Connect</Button>
  </div>
  <p class="text-[12px] text-muted">Your repositories are listed from your GitHub account; any git URL works too.</p>
</div>
