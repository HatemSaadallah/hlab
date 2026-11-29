<script lang="ts">
  // The create area's always-present parts: keyboard shortcuts and window-menu choices,
  // the command palette, the confirmation dialog and toasts. It also opens the welcome
  // page when no project is open, and the prompt page for a project with nothing in it.
  import { listen } from "@tauri-apps/api/event";
  import { untrack } from "svelte";
  import { commands, type CreateStatus } from "$lib/ipc/bindings";
  import type { Live } from "$lib/ipc/live.svelte";
  import { ui } from "$lib/shell/ui.svelte";
  import { actionForKey, onceWithin, type ActionSource, type AppAction } from "./actions";
  import CommandPalette from "./CommandPalette.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import RevisionRequest from "./RevisionRequest.svelte";
  import { runAction } from "./run";
  import Toasts from "./Toasts.svelte";

  let { status }: { status: Live<CreateStatus> } = $props();
  const fresh = onceWithin(400);
  let routed: string | undefined;
  let autoOpened = false;

  async function run(action: AppAction) {
    await runAction(action, await currentStatus());
  }

  /** From a shortcut or the window menu, which can both report one key press. */
  function runOnce(action: AppAction, source: ActionSource) {
    if (fresh(action, source, Date.now())) void run(action);
  }

  // A shortcut pressed while the window is still loading waits for the project.
  async function currentStatus(): Promise<CreateStatus | undefined> {
    if (status.data) return status.data;
    const result = await commands.createStatus();
    return result.status === "ok" ? result.data : undefined;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.repeat) return;
    const action = actionForKey(event);
    if (!action) return;
    event.preventDefault();
    runOnce(action, "key");
  }

  $effect(() => {
    const unlisten = listen<string>("menu-action", (event) => runOnce(event.payload as AppAction, "menu"));
    return () => void unlisten.then((stop) => stop());
  });

  // Route once per project and state, so a late answer never reopens a page the
  // researcher just left.
  $effect(() => {
    const current = status.data;
    if (!current) return;
    const state = !current.hasProject ? "none" : current.emptyProject ? "empty" : "busy";
    const key = `${current.root}\n${state}`;
    untrack(() => {
      if (key === routed) return;
      routed = key;
      if (state === "none" && ui.create === "closed") ui.create = "project";
      if (state === "empty" && ui.create === "closed") ui.create = "prompt";
      if (state === "busy" && autoOpened && ui.create === "prompt") ui.create = "closed";
      autoOpened = state !== "busy";
    });
  });
</script>

<svelte:window {onkeydown} />

<CommandPalette status={status.data} run={(action) => void run(action)} />
<RevisionRequest status={status.data} />
<ConfirmDialog />
<Toasts />
