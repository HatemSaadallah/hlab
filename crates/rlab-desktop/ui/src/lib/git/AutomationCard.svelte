<script lang="ts">
  import { Switch } from "bits-ui";
  import { commands, type RepoView } from "$lib/ipc/bindings";
  import { run } from "./actions.svelte";
  import Card from "./Card.svelte";

  let { repo, working, onchanged }: { repo: RepoView; working: boolean; onchanged: () => void } = $props();

  async function save(autoCommit: boolean, autoPush: boolean) {
    await run("automation", () => commands.gitSaveAutomation(autoCommit, autoPush));
    onchanged();
  }

  const settings = $derived([
    {
      id: "auto-commit",
      label: "Commit each major step when finished",
      detail: "When every substep in a major step passes its check, Assay commits its code and research outputs as one commit (internal .rlab/ metadata and raw runs stay out of git).",
      checked: repo.autoCommit,
      change: (on: boolean) => save(on, repo.autoPush),
    },
    {
      id: "auto-push",
      label: "Push after each milestone commit",
      detail: repo.autoCommit
        ? "Puts every automatic milestone commit on the remote straight away. Off, they wait for you to Sync."
        : "Only matters while automatic milestone commits are on.",
      checked: repo.autoPush,
      change: (on: boolean) => save(repo.autoCommit, on),
    },
  ]);
</script>

<Card title="Automatic commits">
  <div class="space-y-3.5">
    {#each settings as setting (setting.id)}
      <div class="flex items-start gap-3">
        <div class="min-w-0 flex-1">
          <label for="git-{setting.id}" class="text-[13px] font-medium">{setting.label}</label>
          <p class="text-[12px] leading-snug text-muted">{setting.detail}</p>
        </div>
        <Switch.Root
          id="git-{setting.id}"
          checked={setting.checked}
          onCheckedChange={setting.change}
          disabled={working}
          class="mt-0.5 inline-flex h-5 w-9 shrink-0 items-center rounded-full border border-line px-0.5 transition-colors disabled:opacity-45 data-[state=checked]:border-accent data-[state=checked]:bg-accent data-[state=unchecked]:bg-surface-3"
        >
          <Switch.Thumb
            class="pointer-events-none block size-3.5 rounded-full bg-text shadow transition-transform data-[state=checked]:translate-x-4 data-[state=checked]:bg-accent-fg"
          />
        </Switch.Root>
      </div>
    {/each}
  </div>
</Card>
