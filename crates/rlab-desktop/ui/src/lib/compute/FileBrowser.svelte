<script lang="ts">
  // The target's work folder over ssh: folders open in place, a file shows its last lines,
  // and the path above goes back up. Nothing is listed until asked, since each step is ssh.
  import { ChevronRight, Copy, FileText, Folder, FolderOpen, X } from "@lucide/svelte";
  import { commands, type FileEntry, type FilePreview } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import Panel from "$lib/ui/Panel.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import { copy } from "./actions";
  import { bytes } from "./format";
  import { useTab } from "./tab";

  let { name, workdir, sshCommand }: { name: string; workdir: string; sshCommand: string | null } = $props();
  const tab = useTab();

  let path = $state<string[]>([]);
  let entries = $state<FileEntry[] | null>(null);
  let listing = $state(false);
  let error = $state<string | null>(null);
  let preview = $state<FilePreview | null>(null);
  let opening = $state<string | null>(null);

  async function browse(to: string[]) {
    path = to;
    listing = true;
    error = null;
    preview = null;
    const result = await commands.computeListFiles(name, to);
    listing = false;
    if (result.status === "ok") entries = result.data;
    else error = result.error;
  }

  async function show(entry: FileEntry) {
    if (entry.isFolder) return browse([...path, entry.name]);
    opening = entry.name;
    const result = await commands.computeTailFile(name, [...path, entry.name]);
    opening = null;
    if (result.status === "ok") preview = result.data;
    else tab.flash(result.error, true);
  }

  async function copySsh() {
    if (!sshCommand) return;
    const problem = await copy(sshCommand);
    tab.flash(problem ?? `Copied “${sshCommand}”.`, Boolean(problem));
  }
</script>

<Panel title="Files" subtitle="The work folder on {name}">
  {#snippet actions()}
    {#if sshCommand}<Button size="sm" variant="ghost" onclick={copySsh} title={sshCommand}><Copy size={13} /> Copy SSH command</Button>{/if}
  {/snippet}

  {#if entries === null && !listing && !error}
    <div class="flex flex-wrap items-center gap-3">
      <p class="flex-1 text-[12.5px] text-muted">Browse <span class="selectable font-mono text-[12px] text-text">{workdir}</span> and read the end of logs, over SSH.</p>
      <Button size="sm" onclick={() => browse([])}><FolderOpen size={13} /> Show files</Button>
    </div>
  {:else}
    <nav aria-label="Folder" class="mb-2 flex flex-wrap items-center gap-0.5 text-[12.5px]">
      <button type="button" class="rounded px-1 font-mono text-[12px] text-accent hover:bg-surface-2" onclick={() => browse([])}>{workdir}</button>
      {#each path as part, depth (depth)}
        <ChevronRight size={12} class="text-faint" />
        <button type="button" class="rounded px-1 text-accent hover:bg-surface-2" onclick={() => browse(path.slice(0, depth + 1))} aria-current={depth === path.length - 1 ? "location" : undefined}>
          {part}
        </button>
      {/each}
    </nav>
    {#if listing}
      <div class="space-y-1.5" aria-busy="true">{#each [0, 1, 2] as line (line)}<Skeleton class="h-6" />{/each}</div>
    {:else if error}
      <p role="alert" class="selectable rounded-md bg-danger/8 px-2.5 py-2 text-[12.5px] text-danger">{error}</p>
    {:else if entries && entries.length === 0}
      <p class="py-2 text-[12.5px] text-muted">This folder is empty.</p>
    {:else if entries}
      <ul class="-mx-1" aria-label="Files in this folder">
        {#each entries as entry (entry.name)}
          <li>
            <button
              type="button"
              class="grid w-full grid-cols-[16px_minmax(0,1fr)_72px_120px] items-center gap-2 rounded-md px-1.5 py-1 text-left text-[12.5px] hover:bg-surface-2"
              onclick={() => show(entry)}
            >
              {#if entry.isFolder}<Folder size={14} class="text-accent" />{:else}<FileText size={14} class="text-faint" />{/if}
              <span class="truncate {entry.isFolder ? 'text-text' : 'text-muted'}" title={entry.name}>{entry.name}{opening === entry.name ? " …" : ""}</span>
              <span class="text-right text-[11.5px] text-faint tabular-nums">{entry.isFolder ? "" : bytes(entry.sizeBytes)}</span>
              <span class="text-right text-[11.5px] text-faint tabular-nums">{entry.modified}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if preview}
      <div class="mt-3 overflow-hidden rounded-lg border border-line bg-bg">
        <div class="flex items-center gap-2 border-b border-line px-3 py-1.5 text-[11.5px] text-muted">
          <FileText size={12} />
          <span class="min-w-0 flex-1 truncate"><span class="text-text">{preview.name}</span> · last {preview.lines} lines</span>
          <button type="button" class="grid size-5 place-items-center rounded hover:bg-surface-2" aria-label="Close the preview" onclick={() => (preview = null)}><X size={12} /></button>
        </div>
        <pre class="max-h-80 overflow-auto px-3 py-2 font-mono text-[11.5px] leading-relaxed whitespace-pre text-text">{preview.text || "(empty file)"}</pre>
      </div>
    {/if}
  {/if}
</Panel>
