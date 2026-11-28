<script lang="ts">
  // One row per backend: who is signed in, with Log in / Log out and Refresh. Reading an
  // account runs its CLI, so rows load after the dialog opens.
  import { LogIn, LogOut, RefreshCw } from "@lucide/svelte";
  import { commands, type AccountRow, type AccountState, type RunsOn } from "$lib/ipc/bindings";
  import type { Result } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import type { Tone } from "$lib/ui/tone";
  import Confirm from "../parts/Confirm.svelte";
  import type { Notice } from "../session.svelte";

  let rows = $state<AccountRow[]>();
  let busy = $state<RunsOn | "all" | null>(null);
  let notice = $state<Notice & { info?: boolean }>();
  let leaving = $state<AccountRow>();
  let confirmOpen = $state(false);

  const tones: Record<AccountState, Tone> = { "signed-in": "success", "signed-out": "warning", unavailable: "danger" };

  function failed(err: unknown): string {
    return err instanceof Error ? err.message : String(err);
  }

  async function guarded<T>(who: RunsOn | "all", run: () => Promise<Result<T, string>>): Promise<T | undefined> {
    busy = who;
    try {
      const result = await run();
      if (result.status === "ok") return result.data;
      notice = { text: result.error, tone: "danger" };
    } catch (err) {
      notice = { text: failed(err), tone: "danger" };
    } finally {
      busy = null;
    }
    return undefined;
  }

  function replace(row: AccountRow) {
    rows = rows?.map((old) => (old.backend === row.backend ? row : old));
  }

  export async function refreshAll(announce = true) {
    const fresh = await guarded("all", () => commands.settingsAccounts());
    if (!fresh) return;
    rows = fresh;
    if (announce) notice = { text: "Refreshed every account.", tone: "success" };
  }

  async function refresh(row: AccountRow) {
    const update = await guarded(row.backend, () => commands.settingsRefreshAccount(row.backend));
    if (!update) return;
    replace(update.row);
    notice = { text: update.message, tone: update.row.state === "unavailable" ? "danger" : "success" };
  }

  async function logIn(row: AccountRow) {
    const message = await guarded(row.backend, () => commands.settingsLogIn(row.backend));
    if (message) notice = { text: message, tone: "success", info: true };
  }

  async function logOut(row: AccountRow) {
    const update = await guarded(row.backend, () => commands.settingsLogOut(row.backend));
    if (!update) return;
    replace(update.row);
    notice = { text: update.message, tone: "success" };
  }

  $effect(() => {
    void refreshAll(false);
  });
</script>

<div class="divide-y divide-line overflow-hidden rounded-lg border border-line" aria-busy={rows === undefined}>
  {#if rows === undefined}
    {#each [0, 1, 2] as index (index)}
      <div class="flex items-center gap-3 px-3.5 py-3">
        <Skeleton class="size-2 rounded-full" />
        <div class="flex-1 space-y-1.5"><Skeleton class="h-3.5 w-40" /><Skeleton class="h-3 w-56" /></div>
        <Skeleton class="h-7 w-20" />
      </div>
    {/each}
  {:else}
    {#each rows as row (row.backend)}
      <div class="flex items-center gap-3 bg-surface-2/40 px-3.5 py-2.5">
        <StatusDot tone={tones[row.state]} />
        <div class="min-w-0 flex-1">
          <p class="flex items-baseline gap-2 text-[13px]">
            <span class="shrink-0 font-semibold">{row.name}</span>
            <span class="selectable truncate text-muted" title={row.headline}>{row.headline}</span>
          </p>
          {#if row.detail}<p class="selectable truncate text-[12px] text-faint" title={row.detail}>{row.detail}</p>{/if}
          {#if !row.canSignIn}<p class="text-[12px] text-faint">Sign in through Antigravity CLI or the IDE.</p>{/if}
        </div>
        {#if row.canSignIn}
          {#if row.state === "signed-in"}
            <Button
              size="sm"
              disabled={busy !== null}
              onclick={() => {
                leaving = row;
                confirmOpen = true;
              }}><LogOut size={13} />Log out</Button
            >
          {:else}
            <Button size="sm" variant="primary" busy={busy === row.backend} disabled={busy !== null} onclick={() => logIn(row)}>
              <LogIn size={13} />Log in
            </Button>
          {/if}
        {/if}
        <button
          type="button"
          class="grid size-7 place-items-center rounded-md text-muted hover:bg-surface-3 hover:text-text disabled:opacity-40"
          disabled={busy !== null}
          aria-label="Refresh the {row.name} account"
          title="Refresh"
          onclick={() => refresh(row)}
        >
          <RefreshCw size={14} class={busy === row.backend || busy === "all" ? "animate-spin" : ""} />
        </button>
      </div>
    {/each}
  {/if}
</div>

{#if notice}
  <p class="selectable mt-2 text-[12.5px] {notice.tone === 'danger' ? 'text-danger' : notice.info ? 'text-info' : 'text-success'}" aria-live="polite">
    {notice.text}
  </p>
{/if}

<Confirm
  bind:open={confirmOpen}
  title="Log out of {leaving?.name}?"
  detail="Agents that run on {leaving?.name} cannot start until you sign in again."
  confirmLabel="Log out"
  onconfirm={() => leaving && logOut(leaving)}
/>
