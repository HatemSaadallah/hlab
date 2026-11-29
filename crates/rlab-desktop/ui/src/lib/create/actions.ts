// Every app-wide action: the window menu (src/menu.rs sends these ids), the command
// palette and the keyboard shortcuts all go through this list.
import type { CreateStatus } from "$lib/ipc/bindings";

export type AppAction =
  | "new-project"
  | "open-project"
  | "settings"
  | "quit"
  | "new-plan"
  | "change-workflow"
  | "decision-log"
  | "abandon-workflow"
  | "resume-all"
  | "stop-all"
  | "appearance"
  | "text-larger"
  | "text-smaller"
  | "text-reset"
  | "command-palette"
  | "about";

export type ActionGroup = "Project" | "Workflow" | "Agents" | "View" | "Help";

export type ActionInfo = {
  id: AppAction;
  label: string;
  group: ActionGroup;
  /** Keys as shown, e.g. ["Ctrl", "Shift", "P"]. */
  keys?: string[];
  /** Extra words the palette matches on. */
  keywords: string[];
  /** Only offered while a project is open. */
  needsProject?: boolean;
};

export const ACTIONS: ActionInfo[] = [
  { id: "new-plan", label: "New plan from prompt", group: "Workflow", keys: ["Ctrl", "Shift", "P"], keywords: ["prompt", "planner", "workflow", "create"], needsProject: true },
  { id: "change-workflow", label: "Change the workflow…", group: "Workflow", keywords: ["revise", "revision", "redo", "replace", "edit", "notebooks", "steps"], needsProject: true },
  { id: "decision-log", label: "Open decision log", group: "Workflow", keywords: ["history", "decisions", "log"], needsProject: true },
  { id: "abandon-workflow", label: "Abandon workflow…", group: "Workflow", keywords: ["stop", "cancel", "workflow"], needsProject: true },
  { id: "resume-all", label: "Resume all agents", group: "Agents", keywords: ["continue", "start", "agents"], needsProject: true },
  { id: "stop-all", label: "Stop all agents…", group: "Agents", keywords: ["halt", "kill", "agents"], needsProject: true },
  { id: "new-project", label: "New project…", group: "Project", keys: ["Ctrl", "N"], keywords: ["create", "folder", "init"] },
  { id: "open-project", label: "Open project…", group: "Project", keys: ["Ctrl", "O"], keywords: ["folder", "switch", "recent"] },
  { id: "settings", label: "Settings", group: "Project", keys: ["Ctrl", ","], keywords: ["preferences", "options", "agents", "checker"] },
  { id: "quit", label: "Quit rlab", group: "Project", keys: ["Ctrl", "Q"], keywords: ["exit", "close"] },
  { id: "appearance", label: "Appearance…", group: "View", keywords: ["theme", "dark", "light", "colours"] },
  { id: "text-larger", label: "Larger text", group: "View", keys: ["Ctrl", "="], keywords: ["zoom", "font", "size", "bigger"] },
  { id: "text-smaller", label: "Smaller text", group: "View", keys: ["Ctrl", "-"], keywords: ["zoom", "font", "size"] },
  { id: "text-reset", label: "Reset text size", group: "View", keys: ["Ctrl", "0"], keywords: ["zoom", "font", "size", "default"] },
  { id: "about", label: "About rlab", group: "Help", keywords: ["version"] },
];

/** Why the palette cannot run an action right now, or undefined when it can. */
type StatusFacts = Pick<CreateStatus, "hasProject" | "workflowRunning" | "activeAgents"> & Partial<Pick<CreateStatus, "workflow" | "reviseBlocked" | "revising">>;

export function unavailableReason(id: AppAction, status: StatusFacts | undefined): string | undefined {
  const info = ACTIONS.find((action) => action.id === id);
  if (info?.needsProject && !status?.hasProject) return "Needs an open project";
  if (id === "abandon-workflow" && !status?.workflowRunning) return "No workflow running";
  if (id === "stop-all" && !status?.activeAgents) return "No agents running";
  // While a change is drafted the action opens its review, so it stays available.
  if (id === "change-workflow" && !status?.revising) {
    if (!status?.workflow) return "No approved workflow";
    if (status.reviseBlocked) return "A plan is being drafted";
  }
  return undefined;
}

export const GROUP_ORDER: ActionGroup[] = ["Workflow", "Agents", "Project", "View", "Help"];

type KeyPress = Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">;

/** The action a key press asks for. Text size keys (Ctrl+= / - / 0) belong to Settings. */
export function actionForKey(press: KeyPress): AppAction | undefined {
  if (!(press.ctrlKey || press.metaKey) || press.altKey) return undefined;
  const key = press.key.toLowerCase();
  if (press.shiftKey) return key === "p" ? "new-plan" : undefined;
  const plain: Record<string, AppAction> = { n: "new-project", o: "open-project", ",": "settings", q: "quit", k: "command-palette" };
  return plain[key];
}

export type ActionSource = "key" | "menu";

/**
 * The window menu's accelerators and the page's own key handling can both see one key
 * press; a second report of the same action from the other source within `windowMs` is
 * dropped. Two quick presses from the same source both go through.
 */
export function onceWithin(windowMs: number): (action: AppAction, source: ActionSource, now: number) => boolean {
  let last: { action: AppAction; source: ActionSource; at: number } | undefined;
  return (action, source, now) => {
    if (last !== undefined && last.action === action && last.source !== source && now - last.at < windowMs) {
      last = undefined;
      return false;
    }
    last = { action, source, at: now };
    return true;
  };
}
