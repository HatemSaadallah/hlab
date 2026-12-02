<script lang="ts">
  // Files and images attached to a prompt; each can be removed.
  import { FileText, Image as ImageIcon, X } from "@lucide/svelte";
  import { scale } from "svelte/transition";
  import type { Attachment } from "$lib/ipc/bindings";

  let { attachments, onremove }: { attachments: Attachment[]; onremove: (path: string) => void } = $props();
</script>

{#if attachments.length > 0}
  <ul class="flex flex-wrap gap-1.5" aria-label="Attached files">
    {#each attachments as attachment (attachment.path)}
      <li
        transition:scale={{ start: 0.92, duration: 120 }}
        class="flex h-7 max-w-[280px] items-center gap-1.5 rounded-md border border-line bg-surface-2 pr-1 pl-2 text-[12.5px]"
        title={attachment.path}
      >
        {#if attachment.kind === "image"}
          <ImageIcon size={13} class="shrink-0 text-agent" aria-label="Image" />
        {:else}
          <FileText size={13} class="shrink-0 text-info" aria-label="File" />
        {/if}
        <span class="min-w-0 truncate">{attachment.name}</span>
        <button
          type="button"
          class="grid size-5 shrink-0 place-items-center rounded text-faint hover:bg-surface-3 hover:text-text"
          aria-label={`Remove ${attachment.name}`}
          onclick={() => onremove(attachment.path)}
        >
          <X size={12} />
        </button>
      </li>
    {/each}
  </ul>
{/if}
