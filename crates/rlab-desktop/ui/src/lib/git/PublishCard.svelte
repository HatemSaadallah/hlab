<script lang="ts">
  // A project not on GitHub yet: publish it as a new repository, or connect one the
  // researcher already has.
  import { CloudOff, Link, Upload } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import type { Busy, RepoView } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import BranchChip from "./BranchChip.svelte";
  import ConnectForm from "./ConnectForm.svelte";
  import PublishForm from "./PublishForm.svelte";

  type Props = { repo: RepoView; login: string | null; busy: Busy | null; working: boolean; onchanged: () => void; onsignin: () => void };
  let { repo, login, busy, working, onchanged, onsignin }: Props = $props();

  let open = $state<"publish" | "connect" | undefined>();

  function toggle(form: "publish" | "connect") {
    open = open === form ? undefined : form;
  }
</script>

<section class="rounded-panel border border-line bg-surface shadow-panel" aria-label="Publish">
  <div class="flex flex-wrap items-center gap-x-3 gap-y-2 px-4 pt-3.5">
    <div class="grid size-9 shrink-0 place-items-center rounded-lg bg-surface-3 text-muted"><CloudOff size={18} /></div>
    <div class="min-w-0 flex-1">
      <h2 class="text-[14px] font-semibold">This project is only on this computer</h2>
      <p class="text-[12.5px] text-muted">Publish it to GitHub to back it up and share it, or connect a repository you already have.</p>
    </div>
    <BranchChip branch={repo.branch} />
  </div>
  <div class="flex flex-wrap gap-2 px-4 pt-3 pb-3.5">
    <Button variant={open === "publish" ? "primary" : "secondary"} disabled={working} aria-expanded={open === "publish"} onclick={() => toggle("publish")}>
      <Upload size={14} />Publish to GitHub
    </Button>
    <Button variant={open === "connect" ? "primary" : "secondary"} disabled={working} aria-expanded={open === "connect"} onclick={() => toggle("connect")}>
      <Link size={14} />Connect an existing repository
    </Button>
  </div>
  {#if open === "publish"}
    <div transition:slide={{ duration: 160 }} class="border-t border-line bg-surface-2/50 px-4 py-3.5">
      <PublishForm suggestedName={repo.suggestedName} hasCommits={repo.hasCommits} {login} {working} {onchanged} {onsignin} />
    </div>
  {:else if open === "connect"}
    <div transition:slide={{ duration: 160 }} class="border-t border-line bg-surface-2/50 px-4 py-3.5">
      <ConnectForm {working} {onchanged} />
    </div>
  {/if}
  {#if busy}
    <div class="relative h-0.5 overflow-hidden bg-surface-3" aria-hidden="true">
      <span class="absolute inset-y-0 w-1/3 animate-[git-progress_1.1s_ease-in-out_infinite] rounded-full bg-accent"></span>
    </div>
    <div class="flex items-center gap-2 border-t border-line px-4 py-2 text-[12.5px] text-muted" role="status">
      {busy.label}
    </div>
  {/if}
</section>
