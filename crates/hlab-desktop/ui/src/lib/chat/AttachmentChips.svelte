<script lang="ts">
  // Attached files as chips, each with a button that takes it off again.
  import { FileText, Image, X } from "@lucide/svelte";
  import type { ChatAttachment } from "$lib/ipc/bindings";

  let { files, onremove, class: extra = "" }: { files: ChatAttachment[]; onremove: (path: string) => void; class?: string } = $props();
</script>

<ul class="flex flex-wrap gap-1.5 {extra}" aria-label="Attached files">
  {#each files as file (file.path)}
    <li class="flex max-w-[220px] items-center gap-1.5 rounded-md border border-line bg-surface px-2 py-1 text-[12px]" title={file.path}>
      {#if file.image}<Image size={13} class="shrink-0 text-info" />{:else}<FileText size={13} class="shrink-0 text-muted" />{/if}
      <span class="truncate">{file.name}</span>
      <button
        type="button"
        class="grid size-4 shrink-0 place-items-center rounded text-faint hover:bg-surface-3 hover:text-text"
        aria-label={`Remove ${file.name}`}
        onclick={() => onremove(file.path)}
      >
        <X size={12} />
      </button>
    </li>
  {/each}
</ul>
