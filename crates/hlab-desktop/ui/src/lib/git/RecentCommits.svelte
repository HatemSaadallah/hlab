<script lang="ts">
  import { GitCommitHorizontal } from "@lucide/svelte";
  import type { CommitRow } from "$lib/ipc/bindings";
  import Card from "./Card.svelte";
  import { exactTime, relativeTime } from "./format";

  let { commits }: { commits: CommitRow[] } = $props();
</script>

<Card title="Recent commits">
  {#if commits.length === 0}
    <p class="flex items-center gap-2 text-[13px] text-muted"><GitCommitHorizontal size={15} class="text-faint" />No commits yet. Your first one will show here.</p>
  {:else}
    <ol class="-mx-1 space-y-0.5">
      {#each commits as commit (commit.hash)}
        <li class="flex items-baseline gap-3 rounded-md px-1 py-1">
          <span class="selectable w-16 shrink-0 font-mono text-[11.5px] text-faint">{commit.hash}</span>
          <span class="min-w-0 flex-1">
            <span class="block truncate text-[13px]" title={commit.subject}>{commit.subject}</span>
            <span class="block truncate text-[11.5px] text-muted">
              {commit.author} · <time title={exactTime(commit.time)}>{relativeTime(commit.time)}</time>
            </span>
          </span>
        </li>
      {/each}
    </ol>
  {/if}
</Card>
