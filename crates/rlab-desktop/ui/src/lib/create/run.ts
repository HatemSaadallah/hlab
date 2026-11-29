// What each app-wide action does. Rules (what a resume says, whether a workflow can be
// abandoned, what setting a folder up does) live in the Rust commands; this file only
// routes and confirms.
import { commands, type CreateStatus, type SetupQuestion } from "$lib/ipc/bindings";
import { act } from "$lib/ipc/live.svelte";
import { adjust, reset } from "$lib/settings/appearance.svelte";
import { openSettings, ui } from "$lib/shell/ui.svelte";
import { ACTIONS, type AppAction } from "./actions";
import { pickerError, pickFolder } from "./pickers";
import { confirmFirst, createUi, draft, toast } from "./state.svelte";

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
    case "text-larger":
      return adjust("text-size", 1);
    case "text-smaller":
      return adjust("text-size", -1);
    case "text-reset":
      return reset("text-size");
    case "quit":
      return report(await act(() => commands.quitApp()));
    case "new-plan":
      ui.create = "prompt";
      return;
    case "change-workflow":
      return askForChange(status);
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
  const error = await openFolder(folder);
  if (error) toast(error, true);
}

/**
 * Open `folder` as a project. A folder that is not one yet is only set up after the
 * researcher confirms what Assay will write and commit there. Returns an error to show.
 */
export async function openFolder(folder: string): Promise<string | undefined> {
  const result = await commands.openFolder(folder);
  if (result.status === "error") return result.error;
  if (result.data) {
    askToSetUp(result.data);
    return undefined;
  }
  ui.create = "closed";
  return undefined;
}

/** Ask before Assay writes its files into a folder that already holds something. */
export function askToSetUp(question: SetupQuestion) {
  confirmFirst({
    title: question.title,
    detail: question.detail,
    confirmLabel: "Set up project",
    danger: true,
    run: async () => {
      const result = await commands.createProject(question.folder, true);
      if (result.status === "error") return result.error;
      draft.text = "";
      draft.attachments = [];
      ui.create = "prompt";
      return undefined;
    },
  });
}

/**
 * Open the request for a change to the approved workflow, or the review of the change
 * already being drafted.
 */
export async function askForChange(status: CreateStatus | undefined): Promise<void> {
  if (status?.revising) {
    const planner = status.revising;
    ui.create = "closed";
    ui.tab = "playbook";
    return report(await act(() => commands.selectCard(planner)));
  }
  if (status?.reviseBlocked) return toast(status.reviseBlocked);
  createUi.revisionOpen = true;
}

function askToAbandon(status: CreateStatus | undefined) {
  if (!status?.workflow || !status.workflowRunning) return toast("There is no running workflow to abandon.");
  confirmFirst({
    title: "Abandon this workflow?",
    detail: `Agents on “${status.workflow}” stop, and every substep that has not passed is marked abandoned. Finished work and the history stay. You can plan a new workflow afterwards.`,
    confirmLabel: "Abandon workflow",
    danger: true,
    run: () => act(() => commands.abandonWorkflow()),
  });
}

function askToStopAll(status: CreateStatus | undefined) {
  if (!status?.activeAgents) return toast("No agents are running.");
  const count = status.activeAgents === 1 ? "the 1 agent" : `all ${status.activeAgents} agents`;
  confirmFirst({
    title: "Stop all agents?",
    detail: `This stops ${count} working or waiting for a slot, the lead and the planner included. None of them starts again by itself. Their work so far is kept, and Resume all agents picks it up again.`,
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
