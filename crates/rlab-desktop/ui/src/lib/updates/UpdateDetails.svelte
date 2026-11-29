<script lang="ts">
  // A newer release: its notes, where the download stands, why an install waits, and the
  // one thing the researcher can do now. Shared by the top-bar popover and Settings.
  import { CircleAlert, CircleCheck, Clock, Copy, Download, ExternalLink, KeyRound, RotateCcw } from "@lucide/svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import type { UpdateView } from "$lib/ipc/bindings";
  import Markdown from "$lib/chat/Markdown.svelte";
  import { clock } from "$lib/chat/clock.svelte";
  import { ago, exact } from "$lib/compute/format";
  import Button from "$lib/ui/Button.svelte";
  import { runAction } from "./actions";
  import { downloadText } from "./format";

  let { view }: { view: UpdateView } = $props();
  const release = $derived(view.release);
  let busy = $state(false);
  let notice = $state<{ text: string; ok: boolean }>();
  let copied = $state(false);

  const icons = { install: Download, "install-with-password": KeyRound, "open-page": ExternalLink, restart: RotateCcw };

  async function act() {
    busy = true;
    notice = undefined;
    notice = await runAction(view);
    busy = false;
  }

  async function copy(command: string) {
    try {
      await writeText(command);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch (err) {
      notice = { text: `Could not copy the command: ${err instanceof Error ? err.message : String(err)}`, ok: false };
    }
  }
</script>

{#if release}
  <div class="space-y-3">
    <div class="flex items-baseline gap-2">
      <h4 class="text-[14px] font-semibold tracking-tight">Assay {release.version}</h4>
      {#if release.publishedAt != null}
        <span class="text-[12px] text-muted" title={exact(release.publishedAt)}>published {ago(release.publishedAt, clock.now)}</span>
      {/if}
      <span class="flex-1"></span>
      <span class="text-[12px] text-faint tabular-nums">you have {view.currentVersion}</span>
    </div>

    {#if release.notes}
      <div class="max-h-56 overflow-y-auto rounded-lg border border-line bg-bg/40 px-3 py-2 text-[12.5px]">
        <Markdown text={release.notes} />
      </div>
    {:else}
      <p class="text-[12.5px] text-muted">This release came without notes.</p>
    {/if}

    {#if view.phase === "downloading"}
      <div class="space-y-1" role="status">
        <div class="h-1.5 overflow-hidden rounded-full bg-surface-3">
          {#if view.progress != null}
            <div class="h-full rounded-full bg-accent transition-[width]" style="width: {Math.round(view.progress * 100)}%"></div>
          {:else}
            <div class="h-full w-1/3 animate-pulse rounded-full bg-accent"></div>
          {/if}
        </div>
        <p class="text-[12px] text-muted tabular-nums">{downloadText(view.progress)}</p>
      </div>
    {:else if view.phase === "installing"}
      <p class="flex items-center gap-2 text-[12.5px] text-muted" role="status">
        <span class="size-3.5 animate-spin rounded-full border-2 border-accent border-r-transparent"></span>Installing…
      </p>
    {/if}

    {#if view.waiting}
      <p class="flex items-start gap-2 text-[12.5px] text-muted"><Clock size={14} class="mt-0.5 shrink-0 text-faint" />{view.waiting}</p>
    {/if}

    {#if view.manual}
      <div class="space-y-1.5 rounded-lg border border-warning/30 bg-warning/10 px-3 py-2.5">
        <p class="text-[12.5px] text-warning">{view.manual.reason} Run this in a terminal to install it:</p>
        <div class="flex items-center gap-2">
          <code class="selectable min-w-0 flex-1 truncate rounded-md bg-bg/60 px-2 py-1 font-mono text-[12px]" title={view.manual.command}>{view.manual.command}</code>
          <Button size="sm" variant="secondary" onclick={() => copy(view.manual!.command)} aria-label="Copy the install command">
            {#if copied}<CircleCheck size={13} />Copied{:else}<Copy size={13} />Copy{/if}
          </Button>
        </div>
        <p class="selectable truncate text-[12px] text-muted" title={view.manual.file}>Downloaded file: {view.manual.file}</p>
      </div>
    {/if}

    {#if view.error}
      <p class="selectable flex items-start gap-2 text-[12.5px] text-danger" role="alert"><CircleAlert size={14} class="mt-0.5 shrink-0" />{view.error}</p>
    {/if}

    {#if view.action}
      {@const Icon = icons[view.action.action]}
      <div class="flex flex-wrap items-center gap-3">
        <Button variant="primary" size="sm" {busy} disabled={view.action.blocked != null} title={view.action.blocked ?? undefined} onclick={act}>
          <Icon size={13} />{view.action.label}
        </Button>
        {#if view.action.blocked && view.action.blocked !== view.waiting}<span class="text-[12px] text-muted">{view.action.blocked}</span>{/if}
      </div>
    {/if}
    <!-- The manual box already says what happened; a green line under it would read as success. -->
    {#if notice && !(notice.ok && view.manual)}
      <p class="text-[12.5px] {notice.ok ? 'text-success' : 'text-danger'}" role={notice.ok ? "status" : "alert"}>{notice.text}</p>
    {/if}
  </div>
{/if}
