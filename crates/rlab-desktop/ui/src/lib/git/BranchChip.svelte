<script lang="ts">
  import { GitBranch } from "@lucide/svelte";

  let { branch }: { branch: string } = $props();
</script>

<span class="inline-flex max-w-48 items-center gap-1.5 rounded-md bg-surface-2 px-2 py-1 text-[12px] font-medium text-muted" title="Branch {branch}">
  <GitBranch size={13} class="shrink-0" />
  <span class="truncate">{branch}</span>
</span>
