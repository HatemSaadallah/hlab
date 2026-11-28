// What each app-wide action does. Rules (what a resume says, whether a workflow can be
// abandoned) live in the Rust commands; this file only routes and confirms.
import { commands, type CreateStatus } from "$lib/ipc/bindings";
import { act } from "$lib/ipc/live.svelte";
import { openSettings, ui } from "$lib/shell/ui.svelte";
import { ACTIONS, type AppAction } from "./actions";
import { pickerError, pickFolder } from "./pickers";
import { confirmFirst, createUi, toast } from "./state.svelte";

export async function runAction(action: AppAction, status: CreateStatus | undefined): Promise<void> {
  if (needsProject(action) && !status?.hasProject) {
    toast("Open or create a project first.");
    return;
  }
  switch (action) {
    case "new-project":
      ui.create = "project";
      return;
    case "open-project":
      return openProject();
    case "settings":
      return openSettings();
    case "appearance":
      return openSettings("appearance");
    case "quit":
      return report(await act(() => commands.quitApp()));
    case "new-plan":
      ui.create = "prompt";
      return;
    case "decision-log":
      ui.create = "closed";
      ui.tab = "decisions";
      return;
    case "abandon-workflow":
      return askToAbandon(status);
    case "resume-all":
      return say(await commands.resumeAllAgents());
    case "stop-all":
      return askToStopAll(status);
    case "command-palette":
      createUi.paletteOpen = true;
      return;
    case "about":
      return say(await commands.aboutRlab());
  }
}

function needsProject(action: AppAction): boolean {
  return ACTIONS.find((info) => info.id === action)?.needsProject ?? false;
}

export async function openProject(): Promise<void> {
  let folder: string | undefined;
  try {
    folder = await pickFolder("Open project");
  } catch (err) {
    return toast(pickerError(err), true);
  }
  if (!folder) return;
  const picked = folder;
  const error = await act(() => commands.openOrCreateProject(picked));
  if (error) return toast(error, true);
  ui.create = "closed";
}

function askToAbandon(status: CreateStatus | undefined) {
  if (!status?.workflow) return toast("There is no workflow to abandon.");
  confirmFirst({
    title: "Abandon this workflow?",
    detail: `Agents on “${status.workflow}” stop, and every substep that has not passed is marked abandoned. Finished work and the history stay. You can plan a new workflow afterwards.`,
    confirmLabel: "Abandon workflow",
    danger: true,
    run: () => act(() => commands.abandonWorkflow()),
  });
}

function askToStopAll(status: CreateStatus | undefined) {
  if (!status?.liveAgents) return toast("No agents are running.");
  const count = status.liveAgents === 1 ? "the 1 agent" : `all ${status.liveAgents} agents`;
  confirmFirst({
    title: "Stop all agents?",
    detail: `This stops ${count} with a session, the lead and the planner included. Their work so far is kept, and Resume all agents picks it up again.`,
    confirmLabel: "Stop all agents",
    danger: true,
    run: async () => {
      const result = await commands.stopAllAgents();
      if (result.status === "error") return result.error;
      toast(result.data);
      return undefined;
    },
  });
}

function say(result: { status: "ok"; data: string } | { status: "error"; error: string }) {
  if (result.status === "ok") toast(result.data);
  else toast(result.error, true);
}

function report(error: string | undefined) {
  if (error) toast(error, true);
}
