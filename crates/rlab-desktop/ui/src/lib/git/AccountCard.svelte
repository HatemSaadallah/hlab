<script lang="ts">
  // The GitHub account behind publishing, pushing and pulling: who is signed in through the
  // GitHub CLI, signing in with a one-time code, switching and signing out.
  import { Check, Copy, ExternalLink, KeyRound, RefreshCw, TriangleAlert } from "@lucide/svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { slide } from "svelte/transition";
  import { commands, type AccountView } from "$lib/ipc/bindings";
  import type { Live } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { gitUi, openPage, run } from "./actions.svelte";
  import Card from "./Card.svelte";

  type Props = { account: Live<AccountView>; working: boolean; signingIn: boolean; onsignin: () => void; onrecheck: () => void };
  let { account, working, signingIn, onsignin, onrecheck }: Props = $props();

  let copied = $state(false);
  const view = $derived(account.data);
  const status = $derived(view?.status);
  const login = $derived(status?.kind === "signed-in" ? status.login : null);

  async function copyCode(code: string) {
    try {
      await writeText(code);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      copied = false;
    }
  }

  async function signOut(who: string) {
    await run("sign-out", () => commands.gitSignOut(who));
    onrecheck();
  }

  async function cancel() {
    await commands.gitCancelSignIn();
    void account.refresh();
  }
</script>

<Card title="GitHub account">
  {#if account.loading && !view}
    <div class="flex items-center gap-3" aria-label="Checking GitHub…">
      <Skeleton class="size-9 rounded-full" />
      <div class="flex-1 space-y-1.5"><Skeleton class="h-3.5 w-32" /><Skeleton class="h-3 w-48" /></div>
    </div>
  {:else if account.error || !status}
    <p class="text-[12.5px] text-danger">{account.error}</p>
  {:else}
    <div class="flex items-center gap-3">
      {#if login}
        <div class="grid size-9 shrink-0 place-items-center rounded-full bg-accent/15 text-[14px] font-semibold text-accent">{login.charAt(0).toUpperCase()}</div>
      {:else}
        <div class="grid size-9 shrink-0 place-items-center rounded-full bg-surface-3 text-muted">
          {#if status.kind === "unknown"}<TriangleAlert size={16} />{:else}<KeyRound size={16} />{/if}
        </div>
      {/if}
      <div class="min-w-0 flex-1">
        {#if status.kind === "signed-in"}
          <p class="truncate text-[13.5px] font-semibold">{status.login}</p>
          <p class="text-[12px] text-muted">Signed in with the GitHub CLI (gh)</p>
        {:else if status.kind === "signed-out"}
          <p class="text-[13.5px] font-semibold">Not signed in to GitHub</p>
          <p class="text-[12px] leading-snug text-muted">Sign in to publish, push and pull. Assay uses the GitHub CLI; your token stays in its keyring.</p>
        {:else if status.kind === "no-cli"}
          <p class="text-[13.5px] font-semibold">The GitHub CLI (gh) is not installed</p>
          <p class="text-[12px] leading-snug text-muted">Install gh to publish, push and pull with your GitHub account, then check again.</p>
        {:else}
          <p class="text-[13.5px] font-semibold">Could not check the GitHub sign-in</p>
          <p class="selectable text-[12px] leading-snug text-muted">{status.error}</p>
        {/if}
      </div>
    </div>

    <div class="mt-3 flex flex-wrap gap-2">
      {#if status.kind === "signed-in"}
        <Button size="sm" disabled={working || signingIn || view?.signIn !== null} busy={view?.starting} onclick={onsignin}>Switch account</Button>
        <Button size="sm" variant="ghost" disabled={working || view?.signIn !== null} busy={gitUi.pending === "sign-out"} onclick={() => signOut(status.login)}>
          Sign out
        </Button>
      {:else if status.kind === "signed-out"}
        <Button size="sm" variant="primary" disabled={view?.signIn !== null} busy={view?.starting || signingIn} onclick={onsignin}>Sign in with the browser</Button>
      {:else if status.kind === "no-cli"}
        <Button size="sm" onclick={() => openPage("https://cli.github.com")}>How to install gh <ExternalLink size={12} /></Button>
        <Button size="sm" variant="ghost" onclick={onrecheck}><RefreshCw size={13} />Check again</Button>
      {:else}
        <Button size="sm" onclick={onrecheck}><RefreshCw size={13} />Try again</Button>
      {/if}
    </div>

    {#if view?.signIn}
      {@const signIn = view.signIn}
      <div transition:slide={{ duration: 160 }} class="mt-3 rounded-lg border border-info/35 bg-info/8 p-3" role="status">
        <p class="text-[12.5px]">Enter this code on the GitHub page that just opened:</p>
        <div class="mt-2 flex flex-wrap items-center gap-2">
          <span class="selectable rounded-md bg-surface px-2.5 py-1 font-mono text-[18px] font-semibold tracking-[0.18em] text-info">{signIn.code}</span>
          <Button size="sm" variant="ghost" onclick={() => copyCode(signIn.code)}>
            {#if copied}<Check size={13} />Copied{:else}<Copy size={13} />Copy code{/if}
          </Button>
          <Button size="sm" variant="ghost" onclick={() => openPage(signIn.deviceUrl)}>Open the page again</Button>
        </div>
        <div class="mt-2.5 flex items-center gap-2 text-[12px] text-muted">
          <span class="size-1.5 animate-pulse rounded-full bg-info"></span>
          Waiting for GitHub…
          <button type="button" class="ml-auto font-medium text-muted hover:text-text" onclick={cancel}>Cancel</button>
        </div>
      </div>
    {/if}

    {#if view?.notice}
      <p class="mt-2.5 text-[12px] {view.notice.ok ? 'text-success' : 'text-danger'}">{view.notice.text}</p>
    {/if}
  {/if}
</Card>
