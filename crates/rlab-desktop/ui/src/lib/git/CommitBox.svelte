<script lang="ts">
  // The commit message and what to do with it. Ctrl+Enter commits; Ctrl+Shift+Enter
  // commits and syncs.
  import { Check, RefreshCw, WandSparkles } from "@lucide/svelte";
  import { commands, type RepoView } from "$lib/ipc/bindings";
  import { ui } from "$lib/shell/ui.svelte";
  import Button from "$lib/ui/Button.svelte";
  import { gitUi, run } from "./actions.svelte";
  import { commitLabel } from "./format";

  let { repo, working, onchanged }: { repo: RepoView; working: boolean; onchanged: () => void } = $props();

  let message = $state("");
  let problem = $state<string>();
  let box: HTMLTextAreaElement | undefined = $state();
  const nothing = $derived(repo.commit.kind === "nothing" || repo.commit.kind === "only-records");
  const canSync = $derived(repo.remote !== null);

  async function commit(sync: boolean) {
    if (nothing || working) return;
    if (!message.trim()) {
      problem = "Write a commit message first.";
      box?.focus();
      return;
    }
    problem = undefined;
    const done = await run(sync ? "commit-sync" : "commit", () => commands.gitCommit(message, sync));
    if (done) message = "";
    onchanged();
  }

  async function askLead() {
    if (await run("lead", () => commands.gitAskLeadToCommit())) ui.chatOpen = true;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
    event.preventDefault();
    void commit(event.shiftKey && canSync);
  }
</script>

<section class="rounded-panel border border-line bg-surface shadow-panel" aria-label="Commit">
  <div class="p-3">
    <div class="relative">
    <textarea
      bind:this={box}
      bind:value={message}
      {onkeydown}
      oninput={() => (problem = undefined)}
      rows="3"
      aria-label="Commit message"
      aria-invalid={problem !== undefined}
      placeholder={nothing ? "Nothing to commit yet" : "Say what changed and why"}
      class="block max-h-60 min-h-[76px] w-full resize-y rounded-lg border bg-surface-2 px-3 pt-2.5 pb-7 text-[13px] leading-relaxed outline-none placeholder:text-faint focus:border-accent/60 {problem
        ? 'border-danger/60'
        : 'border-line'}"
    ></textarea>
      {#if !nothing}
        <span class="pointer-events-none absolute right-2.5 bottom-2 text-[11px] text-faint" aria-hidden="true">
          <kbd class="rounded border border-line bg-surface px-1 font-sans">Ctrl</kbd>+<kbd class="rounded border border-line bg-surface px-1 font-sans">Enter</kbd> commits
        </span>
      {/if}
    </div>
    {#if problem}<p class="mt-1.5 text-[12px] text-danger" role="alert">{problem}</p>{/if}
    {#if repo.commitNote}<p class="mt-1.5 text-[12px] text-muted">{repo.commitNote}</p>{/if}
    <div class="mt-2.5 flex flex-wrap items-center gap-2">
      <Button variant="primary" disabled={nothing || working} busy={gitUi.pending === "commit"} onclick={() => commit(false)}>
        {#if gitUi.pending !== "commit"}<Check size={14} />{/if}{commitLabel(repo.commit)}
      </Button>
      <span title={canSync ? "Commit, then pull and push (Ctrl+Shift+Enter)" : "Connect a remote repository first"}>
        <Button disabled={nothing || working || !canSync} busy={gitUi.pending === "commit-sync"} onclick={() => commit(true)}>
          {#if gitUi.pending !== "commit-sync"}<RefreshCw size={14} />{/if}Commit &amp; Sync
        </Button>
      </span>
      <Button variant="ghost" disabled={nothing || working} busy={gitUi.pending === "lead"} onclick={askLead}>
        {#if gitUi.pending !== "lead"}<WandSparkles size={14} />{/if}Write the message with the lead
      </Button>
    </div>
  </div>
</section>
