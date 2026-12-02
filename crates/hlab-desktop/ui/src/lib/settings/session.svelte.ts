// One opening of the Settings dialog: what was loaded, the edits on screen per section,
// and saving them. A save writes one section, then everything is read again; sections
// with unsaved edits keep them (see drafts.ts).
import { commands, type AgentForm, type CheckerForm, type SettingsView, type SkillsForm } from "$lib/ipc/bindings";
import type { Result } from "$lib/ipc/live.svelte";
import type { SettingsTab } from "$lib/shell/ui.svelte";
import * as drafts from "./drafts";

export type Values = {
  agent: AgentForm;
  checker: CheckerForm;
  skills: SkillsForm;
  mcp: string;
  projectName: string;
  projectConfig: string;
  projectTargets: string;
  personalTargets: string;
};
export type SectionId = keyof Values;
type Drafts = { [K in SectionId]: drafts.DraftState<Values[K]> };

export const sectionTab: Record<SectionId, SettingsTab> = {
  agent: "agent",
  checker: "checker",
  skills: "skills",
  mcp: "mcp",
  projectName: "project",
  projectConfig: "project",
  projectTargets: "targets",
  personalTargets: "targets",
};

export const tabNames: Record<SettingsTab, string> = {
  agent: "Agent",
  checker: "Core checker",
  skills: "Skills",
  mcp: "Claude MCP",
  project: "Project",
  targets: "Compute targets",
  appearance: "Appearance",
  updates: "Updates",
};

const savers: { [K in SectionId]: (value: Values[K]) => Promise<Result<string, string>> } = {
  agent: (form) => commands.settingsSaveAgent(form),
  checker: (form) => commands.settingsSaveChecker(form),
  skills: (form) => commands.settingsSaveSkills(form),
  mcp: (text) => commands.settingsSaveMcp(text),
  projectName: (name) => commands.settingsSaveProjectName(name),
  projectConfig: (text) => commands.settingsSaveProjectConfig(text),
  projectTargets: (text) => commands.settingsSaveTargets("project", text),
  personalTargets: (text) => commands.settingsSaveTargets("personal", text),
};

const fallbackChecker: CheckerForm = { program: "codex", model: "" };
const noSkills: SkillsForm = { lead: [], planner: [], substeps: [], checker: [] };

function valuesOf(view: SettingsView): Values {
  return {
    agent: view.agent.form,
    checker: view.checker?.form ?? fallbackChecker,
    skills: view.skills?.form ?? noSkills,
    mcp: view.mcp.text,
    projectName: view.project?.name ?? "",
    projectConfig: view.project?.config.text ?? "",
    projectTargets: view.targets.project?.text ?? "",
    personalTargets: view.targets.personal?.text ?? "",
  };
}

function startAll(values: Values): Drafts {
  return {
    agent: drafts.start(values.agent),
    checker: drafts.start(values.checker),
    skills: drafts.start(values.skills),
    mcp: drafts.start(values.mcp),
    projectName: drafts.start(values.projectName),
    projectConfig: drafts.start(values.projectConfig),
    projectTargets: drafts.start(values.projectTargets),
    personalTargets: drafts.start(values.personalTargets),
  };
}

export type Notice = { text: string; tone: "success" | "danger" };

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export class SettingsSession {
  view = $state<SettingsView>();
  loadError = $state<string>();
  drafts = $state<Drafts>();
  busy = $state<SectionId | "checks" | "plan-review" | "install" | null>(null);
  notices = $state<Partial<Record<SectionId | "checks" | "plan-review" | "install", Notice>>>({});

  async load(): Promise<void> {
    let result: Result<SettingsView, string>;
    try {
      result = await commands.settingsLoad();
    } catch (err) {
      this.loadError = message(err);
      return;
    }
    if (result.status === "error") {
      this.loadError = result.error;
      return;
    }
    this.loadError = undefined;
    this.view = result.data;
    const values = valuesOf(result.data);
    if (!this.drafts) {
      this.drafts = startAll(values);
      return;
    }
    for (const id of Object.keys(values) as SectionId[]) this.rebase(id, values);
  }

  private setDraft<K extends SectionId>(id: K, next: drafts.DraftState<Values[K]>) {
    (this.drafts as Record<SectionId, drafts.DraftState<Values[SectionId]>>)[id] = next;
  }

  private rebase<K extends SectionId>(id: K, values: Values) {
    this.setDraft(id, drafts.rebase(this.drafts![id], values[id]));
  }

  dirty(id: SectionId): boolean {
    return this.drafts ? drafts.isDirty(this.drafts[id]) : false;
  }

  stale(id: SectionId): boolean {
    return this.drafts ? drafts.isStale(this.drafts[id]) : false;
  }

  /** Tabs with unsaved edits, in the order the dialog lists them. */
  dirtyTabs(): SettingsTab[] {
    const ids = Object.keys(sectionTab) as SectionId[];
    const tabs = ids.filter((id) => this.dirty(id)).map((id) => sectionTab[id]);
    return [...new Set(tabs)];
  }

  discard<K extends SectionId>(id: K) {
    this.setDraft(id, drafts.discard(this.drafts![id]));
    delete this.notices[id];
  }

  async save<K extends SectionId>(id: K): Promise<boolean> {
    if (!this.drafts || this.busy) return false;
    this.busy = id;
    const snapshot = drafts.copy(this.drafts[id].value);
    try {
      const result = await savers[id](snapshot);
      if (result.status === "ok") {
        this.setDraft(id, drafts.accept(this.drafts[id], snapshot));
        this.notices[id] = { text: result.data, tone: "success" };
      } else {
        this.notices[id] = { text: result.error, tone: "danger" };
      }
      await this.load();
      return result.status === "ok";
    } catch (err) {
      this.notices[id] = { text: message(err), tone: "danger" };
      return false;
    } finally {
      this.busy = null;
    }
  }

  /** Install superpowers for the researcher's Claude Code, then read the skills again. */
  async installSuperpowers(): Promise<void> {
    this.busy = "install";
    try {
      const result = await commands.settingsInstallSuperpowers();
      this.notices.install =
        result.status === "ok" ? { text: result.data, tone: "success" } : { text: result.error, tone: "danger" };
      await this.load();
    } catch (err) {
      this.notices.install = { text: message(err), tone: "danger" };
    } finally {
      this.busy = null;
    }
  }

  /** Whether full runs need a reviewed plan first; saved at once. */
  async setPlanReview(on: boolean): Promise<void> {
    this.busy = "plan-review";
    try {
      const result = await commands.settingsSetPlanReview(on);
      this.notices["plan-review"] =
        result.status === "ok" ? { text: result.data, tone: "success" } : { text: result.error, tone: "danger" };
      await this.load();
    } catch (err) {
      this.notices["plan-review"] = { text: message(err), tone: "danger" };
    } finally {
      this.busy = null;
    }
  }

  /** Independent checks on or off; saved at once, like a switch should be. */
  async setChecks(enabled: boolean): Promise<void> {
    this.busy = "checks";
    try {
      const result = await commands.settingsSetChecksEnabled(enabled);
      this.notices.checks =
        result.status === "ok" ? { text: result.data, tone: "success" } : { text: result.error, tone: "danger" };
      await this.load();
    } catch (err) {
      this.notices.checks = { text: message(err), tone: "danger" };
    } finally {
      this.busy = null;
    }
  }
}
