<script lang="ts">
  // New project (Ctrl+N), and the welcome page when no project is open: create one in a
  // new folder, or open an existing one.
  import { FlaskConical, Folder, FolderOpen, FolderPlus, History, X } from "@lucide/svelte";
  import { onMount, tick } from "svelte";
  import { commands, type CreateStatus, type ProjectChoices } from "$lib/ipc/bindings";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Skeleton from "$lib/ui/Skeleton.svelte";
  import Keys from "./Keys.svelte";
  import { pickerError, pickFolder } from "./pickers";
  import { askToSetUp, openFolder, openProject } from "./run";
  import { dialogOpen, draft } from "./state.svelte";

  let { status }: { status: CreateStatus | undefined } = $props();

  let folder = $state("");
  let choices = $state<ProjectChoices>();
  let error = $state<string>();
  let busy = $state<string>();
  let input = $state<HTMLInputElement>();
  const welcome = $derived(status !== undefined && !status.hasProject);
  const openRoot = $derived(status?.hasProject ? status.root : undefined);

  onMount(async () => {
    const result = await commands.projectChoices();
    if (result.status === "error") return;
    choices = result.data;
    if (!folder) folder = result.data.suggestedFolder;
    await tick();
    input?.focus();
    // The suggestion ends in a name to replace: typing overwrites it, never the parent.
    const name = folder.lastIndexOf("/") + 1;
    input?.setSelectionRange(name, folder.length);
  });

  async function browse() {
    try {
      const picked = await pickFolder("Choose folder", folder || undefined);
      if (picked) folder = picked;
      error = undefined;
    } catch (err) {
      error = pickerError(err);
    }
  }

  async function create() {
    busy = "create";
    const result = await commands.createProject(folder, false);
    busy = undefined;
    if (result.status === "error") {
      error = result.error;
      return;
    }
    error = undefined;
    // The folder already holds files: say what Assay will write and commit, then ask.
    if (result.data) return askToSetUp(result.data);
    draft.text = "";
    draft.attachments = [];
    ui.create = "prompt";
  }

  async function openRecent(path: string) {
    busy = path;
    error = await openFolder(path);
    busy = undefined;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && !welcome && !dialogOpen()) ui.create = "closed";
  }
</script>

<svelte:window {onkeydown} />

<div class="relative mx-auto flex w-full max-w-[920px] flex-col gap-8 px-8 py-14">
  <header class="flex items-start gap-4">
    <div class="grid size-11 shrink-0 place-items-center rounded-xl bg-accent/15 text-accent"><FlaskConical size={22} /></div>
    <div class="min-w-0 flex-1">
      <h1 class="text-[22px] font-semibold tracking-tight">{welcome ? "Welcome to rlab" : "Start a new project"}</h1>
      <p class="mt-1 max-w-xl text-[13.5px] leading-relaxed text-muted">
        A project is a folder where agents plan, run and check your research. Assay keeps its records in a <code class="font-mono text-[12.5px] text-text">research/</code> folder inside it.
      </p>
    </div>
    {#if !welcome}
      <Button variant="ghost" onclick={() => (ui.create = "closed")} aria-label="Cancel">
        <X size={15} />Cancel<Keys keys={["Esc"]} />
      </Button>
    {/if}
  </header>

  <div class="grid gap-4 md:grid-cols-[1.2fr_1fr]">
    <section class="rounded-panel border border-line bg-surface p-5 shadow-panel" aria-labelledby="create-heading">
      <div class="flex items-center gap-2">
        <FolderPlus size={16} class="text-accent" />
        <h2 id="create-heading" class="text-[14px] font-semibold">Create a project</h2>
      </div>
      <p class="mt-1 text-[12.5px] text-muted">The folder is created if it does not exist yet. One that already holds files is set up only after you confirm.</p>
      <form class="mt-4 flex flex-col gap-3" onsubmit={(event) => (event.preventDefault(), create())}>
        <label class="flex flex-col gap-1.5">
          <span class="text-[12px] font-medium text-muted">Folder</span>
          <span class="flex gap-2">
            <span class="flex h-9 min-w-0 flex-1 items-center gap-2 rounded-lg border bg-surface-2 px-2.5 transition-[border-color,box-shadow] focus-within:border-accent/70 focus-within:ring-2 focus-within:ring-accent/20 {error ? 'border-danger/50' : 'border-line'}">
              <Folder size={14} class="shrink-0 text-faint" />
              <input
                bind:this={input}
                bind:value={folder}
                placeholder="Project folder path"
                spellcheck="false"
                aria-invalid={error !== undefined}
                aria-describedby={error ? "create-error" : undefined}
                class="min-w-0 flex-1 bg-transparent font-mono text-[12.5px] outline-none placeholder:font-sans placeholder:text-faint focus-visible:outline-none!"
              />
            </span>
            <Button type="button" onclick={browse}>Browse…</Button>
          </span>
        </label>
        {#if error}<p id="create-error" role="alert" class="selectable text-[12.5px] text-danger">{error}</p>{/if}
        <div class="flex items-center justify-end gap-3 pt-1">
          <span class="text-[12px] text-faint">Next, you describe what to research.</span>
          <Button type="submit" variant="primary" busy={busy === "create"} disabled={busy !== undefined}>Create project</Button>
        </div>
      </form>
    </section>

    <section class="flex flex-col rounded-panel border border-line bg-surface p-5 shadow-panel" aria-labelledby="open-heading">
      <div class="flex items-center gap-2">
        <FolderOpen size={16} class="text-info" />
        <h2 id="open-heading" class="text-[14px] font-semibold">Open a project</h2>
      </div>
      <p class="mt-1 text-[12.5px] text-muted">A folder that is not a project yet is set up only after you confirm.</p>
      <Button class="mt-4 self-start" onclick={openProject}>Open folder…<Keys keys={["Ctrl", "O"]} /></Button>
      <div class="mt-5 flex items-center gap-1.5 text-[11.5px] font-semibold tracking-wide text-faint uppercase"><History size={12} />Recent</div>
      <ul class="mt-2 flex flex-col gap-0.5" aria-label="Recent projects">
        {#if !choices}
          {#each [0, 1, 2] as row (row)}<li><Skeleton class="h-10 w-full" /></li>{/each}
        {:else if choices.recent.length === 0}
          <li class="rounded-lg border border-dashed border-line px-3 py-4 text-center text-[12.5px] text-muted">Projects you open appear here.</li>
        {:else}
          {#each choices.recent as project (project.path)}
            <li>
              <button
                type="button"
                class="flex w-full flex-col rounded-lg px-2.5 py-1.5 text-left transition-colors hover:bg-surface-2 disabled:opacity-50 {project.path === openRoot ? 'bg-surface-2' : ''}"
                disabled={busy !== undefined}
                onclick={() => openRecent(project.path)}
                title={project.path}
              >
                <span class="truncate text-[13px] font-medium">{project.name}{#if project.path === openRoot}<span class="ml-2 text-[11.5px] font-normal text-faint">open now</span>{/if}</span>
                <span class="truncate font-mono text-[11.5px] text-faint">{project.path}</span>
              </button>
            </li>
          {/each}
        {/if}
      </ul>
    </section>
  </div>
</div>
