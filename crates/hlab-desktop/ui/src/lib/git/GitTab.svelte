<script lang="ts">
  // The Git tab, laid out like VS Code's Source Control: the repository and Sync (or
  // Publish / Connect when it is not on GitHub yet), the commit box, the changes,
  // automatic commits, the GitHub account and the recent commits. Wide enough, the account
  // and history move into a column of their own.
  import { TriangleAlert } from "@lucide/svelte";
  import { commands } from "$lib/ipc/bindings";
  import { Live } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import AccountCard from "./AccountCard.svelte";
  import { gitUi, startSignIn } from "./actions.svelte";
  import AutomationCard from "./AutomationCard.svelte";
  import ChangeList from "./ChangeList.svelte";
  import CommitBox from "./CommitBox.svelte";
  import MessageLine from "./MessageLine.svelte";
  import NotARepo from "./NotARepo.svelte";
  import PublishCard from "./PublishCard.svelte";
  import RecentCommits from "./RecentCommits.svelte";
  import RepositoryCard from "./RepositoryCard.svelte";

  const overview = new Live(() => commands.gitOverview());
  // Who is signed in is read afresh when the tab opens (it may have changed in a
  // terminal), then kept by the Rust side until an account action changes it.
  let fresh = true;
  const account = new Live(() => {
    const refresh = fresh;
    fresh = false;
    return commands.gitAccount(refresh);
  });

  let signingIn = $state(false);
  const repo = $derived(overview.data?.repo ?? null);
  const busy = $derived(overview.data?.busy ?? null);
  const working = $derived(busy !== null || gitUi.pending !== undefined);
  const login = $derived(account.data?.status.kind === "signed-in" ? account.data.status.login : null);

  function refresh() {
    void overview.refresh();
  }

  function recheckAccount() {
    fresh = true;
    void account.refresh();
  }

  async function signIn() {
    signingIn = true;
    await startSignIn(() => (signingIn = false));
    void account.refresh();
  }
</script>

<div class="@container min-h-full">
  <div class="mx-auto max-w-[1200px] space-y-3 p-4">
    {#if overview.loading && !overview.data}
      <div class="space-y-3" aria-label="Reading the repository…">
        <Skeleton class="h-[68px] w-full rounded-panel" />
        <Skeleton class="h-[132px] w-full rounded-panel" />
        <Skeleton class="h-48 w-full rounded-panel" />
      </div>
    {:else if overview.error && !overview.data}
      <div class="rounded-panel border border-line bg-surface">
        <EmptyState icon={TriangleAlert} title="Could not read the repository" detail={overview.error}>
          <Button class="mt-2" onclick={refresh}>Try again</Button>
        </EmptyState>
      </div>
    {:else if overview.data && !overview.data.isRepo}
      <MessageLine />
      <NotARepo onchanged={refresh} />
    {:else if repo}
      {#if overview.error}
        <p role="alert" class="flex items-start gap-2 rounded-panel border border-danger/30 bg-danger/8 px-3 py-2 text-[12.5px] text-danger">
          <TriangleAlert size={14} class="mt-0.5 shrink-0" />
          <span class="min-w-0 break-words">Could not refresh, so this may be out of date: {overview.error}</span>
        </p>
      {/if}
      {#if repo.inside}
        <p class="rounded-panel border border-line bg-surface px-3 py-2 text-[12.5px] text-muted">
          This project is a folder inside the repository at <span class="font-mono text-[12px] text-text">{repo.inside}</span>. Changes and commits here
          cover this folder only, but syncing pushes and pulls that whole repository.
        </p>
      {/if}
      {#if repo.remote}
        <RepositoryCard {repo} remote={repo.remote} {busy} {working} onchanged={refresh} />
      {:else}
        <PublishCard {repo} {login} {busy} {working} onchanged={refresh} onsignin={signIn} />
      {/if}
      <MessageLine />
      <div class="grid items-start gap-3 @4xl:grid-cols-[minmax(0,1fr)_minmax(300px,360px)]">
        <div class="min-w-0 space-y-3">
          <CommitBox {repo} {working} onchanged={refresh} />
          <ChangeList {repo} {working} onchanged={refresh} />
        </div>
        <div class="min-w-0 space-y-3">
          <AccountCard {account} {working} {signingIn} onsignin={signIn} onrecheck={recheckAccount} />
          <AutomationCard {repo} {working} onchanged={refresh} />
          <RecentCommits commits={repo.recent} />
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  @keyframes -global-git-progress {
    0% {
      left: -33%;
    }
    100% {
      left: 100%;
    }
  }
</style>
