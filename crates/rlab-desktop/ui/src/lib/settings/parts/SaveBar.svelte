<script lang="ts">
  // The foot of a section: whether there are unsaved edits, what the last save said, a
  // warning when the file changed under the edits, and Discard / Save.
  import { CircleAlert, CircleCheck, RefreshCw } from "@lucide/svelte";
  import Button from "$lib/ui/Button.svelte";
  import type { Notice } from "../session.svelte";

  type Props = {
    label: string;
    dirty: boolean;
    stale?: boolean;
    busy?: boolean;
    blocked?: boolean;
    notice?: Notice;
    shortcut?: string;
    onsave: () => void;
    ondiscard: () => void;
  };
  let { label, dirty, stale = false, busy = false, blocked = false, notice, shortcut, onsave, ondiscard }: Props = $props();
</script>

<div class="space-y-2.5">
  {#if stale}
    <div class="flex items-center gap-2 rounded-lg border border-warning/30 bg-warning/10 px-3 py-2 text-[12.5px] text-warning" role="status">
      <CircleAlert size={14} class="shrink-0" />
      <span class="min-w-0 flex-1">This changed on disk after you started editing. Saving replaces that change with yours.</span>
      <button type="button" class="inline-flex shrink-0 items-center gap-1 font-medium underline-offset-2 hover:underline" onclick={ondiscard}>
        <RefreshCw size={12} /> Load the new version
      </button>
    </div>
  {/if}
  <div class="flex min-h-8.5 items-center gap-3">
    <div class="min-w-0 flex-1 text-[12.5px]" aria-live="polite">
      {#if notice && !(dirty && notice.tone === "success")}
        <p class="flex items-start gap-1.5 {notice.tone === 'success' ? 'text-success' : 'text-danger'}">
          {#if notice.tone === "success"}<CircleCheck size={14} class="mt-px shrink-0" />{:else}<CircleAlert size={14} class="mt-px shrink-0" />{/if}
          <span class="selectable">{notice.text}</span>
        </p>
      {:else if dirty}
        <p class="flex items-center gap-2 text-muted"><span class="size-1.5 rounded-full bg-warning"></span>Unsaved changes</p>
      {/if}
    </div>
    {#if dirty}<Button variant="ghost" disabled={busy} onclick={ondiscard}>Discard</Button>{/if}
    <Button variant="primary" {busy} disabled={!dirty || blocked} onclick={onsave} title={shortcut}>{label}</Button>
  </div>
</div>
