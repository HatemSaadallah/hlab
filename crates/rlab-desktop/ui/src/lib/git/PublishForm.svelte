<script lang="ts">
  import { Globe, Lock } from "@lucide/svelte";
  import { commands } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import { gitUi, run } from "./actions.svelte";

  type Props = { suggestedName: string; hasCommits: boolean; login: string | null; working: boolean; onchanged: () => void; onsignin: () => void };
  let { suggestedName, hasCommits, login, working, onchanged, onsignin }: Props = $props();

  // Starts from the folder's name; the researcher's edits are kept from then on.
  // svelte-ignore state_referenced_locally
  let name = $state(suggestedName);
  let visibility = $state<"private" | "public">("private");
  let problem = $state<string | null>(null);

  $effect(() => {
    const checked = name;
    void commands.gitCheckRepoName(checked).then((result) => {
      if (result.status === "ok" && checked === name) problem = result.data;
    });
  });

  const ready = $derived(hasCommits && login !== null && problem === null && !working);

  async function publish() {
    if (!ready) return;
    await run("publish", () => commands.gitPublish(name, visibility === "public"));
    onchanged();
  }

  const choice = "flex h-8.5 items-center gap-1.5 px-3 text-[12.5px] font-medium transition-colors";
</script>

<div class="flex flex-wrap items-center gap-2">
  <label class="flex h-8.5 min-w-60 flex-1 items-center rounded-lg border border-line bg-surface focus-within:border-accent/60 {problem ? 'border-danger/50' : ''}">
    <span class="pl-3 text-[13px] text-muted">{login ?? "you"} /</span>
    <input
      bind:value={name}
      onkeydown={(event) => event.key === "Enter" && publish()}
      aria-label="Repository name"
      aria-invalid={problem !== null}
      placeholder="Repository name"
      class="h-full min-w-0 flex-1 bg-transparent px-1.5 text-[13px] outline-none"
    />
  </label>
  <div class="flex overflow-hidden rounded-lg border border-line" role="radiogroup" aria-label="Who can see it">
    <button
      type="button"
      role="radio"
      aria-checked={visibility === "private"}
      class="{choice} {visibility === 'private' ? 'bg-surface-3 text-text' : 'text-muted hover:text-text'}"
      onclick={() => (visibility = "private")}
    >
      <Lock size={13} />Private
    </button>
    <button
      type="button"
      role="radio"
      aria-checked={visibility === "public"}
      class="{choice} border-l border-line {visibility === 'public' ? 'bg-surface-3 text-text' : 'text-muted hover:text-text'}"
      onclick={() => (visibility = "public")}
    >
      <Globe size={13} />Public
    </button>
  </div>
  <Button variant="primary" disabled={!ready} busy={gitUi.pending === "publish"} onclick={publish}>Publish</Button>
</div>
{#if problem}
  <p class="mt-2 text-[12px] text-danger">{problem}</p>
{:else if !hasCommits}
  <p class="mt-2 text-[12px] text-muted">Commit your files first: publishing pushes the branch, and it has no commits yet.</p>
{:else if login === null}
  <p class="mt-2 text-[12px] text-muted">
    Publishing creates the repository on your GitHub account, so sign in first.
    <button type="button" class="font-medium text-accent hover:underline" onclick={onsignin}>Sign in to GitHub</button>
  </p>
{:else}
  <p class="mt-2 text-[12px] text-muted">
    Creates {visibility === "private" ? "a private" : "a public"} repository on your account, makes it this project's remote and pushes the branch.
    {visibility === "public" ? "Anyone on the internet will be able to see it." : "Only you, and people you invite, can see it."}
  </p>
{/if}
