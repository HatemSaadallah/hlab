// Window-level UI state shared between areas (which tab, which panel is open). Data from
// the workspace never lives here; it comes from commands through `Live`.
export type InspectorTab = "playbook" | "timeline" | "runs" | "review" | "git" | "compute" | "decisions";
export type SettingsTab = "agent" | "checker" | "mcp" | "project" | "targets" | "appearance";

export const ui = $state({
  tab: "playbook" as InspectorTab,
  boardOpen: true,
  chatOpen: true,
  settingsOpen: false,
  settingsTab: "agent" as SettingsTab,
  /** The new-project row or the plan-from-prompt page. */
  create: "closed" as "closed" | "project" | "prompt",
});

export function openSettings(tab: SettingsTab = "agent") {
  ui.settingsTab = tab;
  ui.settingsOpen = true;
}
