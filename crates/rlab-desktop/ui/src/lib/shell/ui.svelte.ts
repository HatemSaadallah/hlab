// Window-level UI state shared between areas (which tab, which panel is open). Data from
// the workspace never lives here; it comes from commands through `Live`.
export type InspectorTab = "playbook" | "timeline" | "runs" | "review" | "findings" | "git" | "compute" | "decisions";
export type SettingsTab = "agent" | "checker" | "skills" | "mcp" | "project" | "targets" | "appearance" | "updates";

export const ui = $state({
  tab: "playbook" as InspectorTab,
  boardOpen: true,
  chatOpen: true,
  /** Raised to put the cursor in the chat's message box. */
  focusChat: 0,
  settingsOpen: false,
  settingsTab: "agent" as SettingsTab,
  /** The new-project row or the plan-from-prompt page. */
  create: "closed" as "closed" | "project" | "prompt",
});

/** Open Settings on `tab`; without one, an open dialog keeps its tab and a closed one opens on Agent. */
export function openSettings(tab?: SettingsTab) {
  ui.settingsTab = tab ?? (ui.settingsOpen ? ui.settingsTab : "agent");
  ui.settingsOpen = true;
}
