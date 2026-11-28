<script lang="ts">
  // One file's changes, coloured like a unified diff, with old and new line numbers.
  // Loaded again whenever the repository changes, keeping the last one on screen meanwhile.
  import { commands, type DiffLine, type DiffView } from "$lib/ipc/bindings";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { humanSize, plural } from "./format";

  let { path, revision }: { path: string; revision: unknown } = $props();

  let diff = $state<DiffView>();
  let error = $state<string>();
  let asked = 0;

  $effect(() => {
    void revision;
    const ask = ++asked;
    const wanted = path;
    void commands.gitDiff(wanted).then((result) => {
      if (ask !== asked) return;
      if (result.status === "ok") {
        diff = result.data;
        error = undefined;
      } else {
        error = result.error;
      }
    });
  });

  const shown = $derived(diff?.path === path ? diff : undefined);

  const row: Record<DiffLine["kind"], string> = {
    added: "bg-success/10",
    removed: "bg-danger/10",
    context: "",
    hunk: "bg-info/8 text-info",
    section: "bg-surface-3 font-sans font-semibold text-muted",
    note: "italic text-faint",
  };
  const sign: Record<DiffLine["kind"], string> = { added: "+", removed: "−", context: "", hunk: "", section: "", note: "" };
  const signTone: Record<DiffLine["kind"], string> = { added: "text-success", removed: "text-danger", context: "", hunk: "", section: "", note: "" };
</script>

<div class="mt-1 mb-2 ml-2.5 overflow-hidden rounded-lg border border-line bg-bg" aria-label="Changes to {path}" role="region">
  {#if error && !shown}
    <p class="p-3 text-[12.5px] text-danger">{error}</p>
  {:else if !shown}
    <div class="space-y-1.5 p-3">
      <Skeleton class="h-3.5 w-2/3" /><Skeleton class="h-3.5 w-1/2" /><Skeleton class="h-3.5 w-3/5" />
    </div>
  {:else if shown.notice?.kind === "binary"}
    <p class="p-3 text-[12.5px] text-muted">This is a binary file, so there is no text to compare.</p>
  {:else if shown.notice?.kind === "too-large"}
    <p class="p-3 text-[12.5px] text-muted">This new file is {humanSize(shown.notice.bytes)}, too large to show here.</p>
  {:else if shown.lines.length === 0}
    <p class="p-3 text-[12.5px] text-muted">No line changes: only the file's mode or name changed.</p>
  {:else}
    <div class="flex items-center gap-3 border-b border-line px-3 py-1.5 text-[11.5px] text-muted tabular-nums">
      <span class="text-success">+{shown.added}</span>
      <span class="text-danger">−{shown.removed}</span>
      <span class="ml-auto truncate font-mono text-faint">{path}</span>
    </div>
    <div class="selectable max-h-[420px] overflow-auto font-mono text-[12px] leading-[1.6]">
      <table class="w-full border-collapse">
        <tbody>
          {#each shown.lines as line, index (index)}
            <tr class={row[line.kind]}>
              {#if line.kind === "hunk" || line.kind === "section" || line.kind === "note"}
                <td colspan="4" class="px-3 py-0.5 whitespace-pre">{line.text}</td>
              {:else}
                <td class="w-10 pr-2 pl-3 text-right text-faint select-none">{line.oldLine ?? ""}</td>
                <td class="w-10 pr-2 text-right text-faint select-none">{line.newLine ?? ""}</td>
                <td class="w-4 text-center select-none {signTone[line.kind]}">{sign[line.kind]}</td>
                <td class="pr-4 whitespace-pre">{line.text}</td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if shown.cut > 0}
      <p class="border-t border-line px-3 py-1.5 text-[12px] text-muted">{plural(shown.cut, "more line")} not shown.</p>
    {/if}
  {/if}
</div>
