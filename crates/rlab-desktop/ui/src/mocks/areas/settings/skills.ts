// Fake Skills tab data: superpowers 7.0.2 and the project's rules skill, with Assay's
// defaults until the researcher saves. Scenarios: `window.__settingsScenario =
// { noSuperpowers: true }` (offer the install) or `{ skillsLocked: true }`.
import type { BackendNote, RoleView, SkillPack, SkillRow, SkillsForm, SkillsView } from "$lib/ipc/bindings";

type Scenario = { noSuperpowers?: boolean; skillsLocked?: boolean };
const scenario = (): Scenario => (globalThis as { __settingsScenario?: Scenario }).__settingsScenario ?? {};

const superpowers: [string, string][] = [
  ["brainstorming", "You MUST use this before any creative work - creating features, building components, adding functionality, modifying behavior, or planning anything new."],
  ["diagnosing-superpowers", "Use when a superpowers session went wrong and your human partner wants to know why — repeated work, ignored plans, stumbles or poor results."],
  ["dispatching-parallel-agents", "Use when facing 2+ independent tasks that can be worked on without shared state or sequential dependencies"],
  ["executing-plans", "Use when executing an implementation plan in the current session as the implementer yourself"],
  ["finishing-a-development-branch", "Use when implementation is complete, all tests pass, and you need to decide how to integrate the work"],
  ["receiving-code-review", "Use when receiving code review feedback, before implementing suggestions, especially if feedback seems unclear or technically questionable"],
  ["requesting-code-review", "Use when completing tasks, implementing major features, or before merging to verify work meets requirements"],
  ["subagent-driven-development", "Use when executing implementation plans with independent tasks in the current session"],
  ["systematic-debugging", "Use when encountering any bug, test failure, or unexpected behavior, before proposing fixes"],
  ["test-driven-development", "Use when implementing any feature or bugfix, before writing implementation code"],
  ["using-git-worktrees", "Use when starting feature work that needs isolation from current workspace or before executing implementation plans"],
  ["using-superpowers", "Use when starting any conversation - establishes how to find and use skills, requiring skill invocation before ANY response"],
  ["verification-before-completion", "Use when about to claim work is complete, fixed, or passing, before committing or creating PRs - evidence before assertions always"],
  ["writing-plans", "Use when you have a spec or requirements for a multi-step task, before touching code"],
  ["writing-skills", "Use when creating new skills, editing existing skills, or verifying skills work before deployment"],
];

const whyOff: Record<string, string> = {
  "using-git-worktrees": "Assay gives each substep its place to work and commits for it.",
  "finishing-a-development-branch": "It offers merges and pull requests; Assay commits each passed substep and merges nothing.",
  "subagent-driven-development": "Assay already splits the work into substeps, each with its own agent and check.",
  "dispatching-parallel-agents": "rlab runs independent substeps side by side itself.",
  "executing-plans": "Assay carries out the approved workflow substep by substep.",
  "using-superpowers": "It tells agents to invoke skills before any reply, which fights Assay's own flow.",
  "requesting-code-review": "Assay has its own independent checker for every substep.",
};

const sp = (name: string) => `superpowers/${name}`;
const rules = "project/project-rules";

const defaults: SkillsForm = {
  lead: [rules, sp("systematic-debugging"), sp("verification-before-completion")],
  planner: [rules, sp("brainstorming"), sp("writing-plans")],
  substeps: [rules, sp("receiving-code-review"), sp("systematic-debugging"), sp("test-driven-development"), sp("verification-before-completion")],
  checker: [],
};

const state = { form: null as SkillsForm | null, installed: false };

const roles: RoleView[] = [
  { id: "lead", label: "Lead", detail: "The project chat's agent." },
  { id: "planner", label: "Planner", detail: "Drafts and revises the workflow." },
  { id: "substeps", label: "Substeps", detail: "The agents doing each substep." },
  { id: "checker", label: "Checker", detail: "Reviews each substep independently." },
];

function backends(): BackendNote[] {
  return [
    { backend: "Claude Code", limited: false, text: "Gets exactly these skills. In Assay's sessions your installed plugins with skills are switched off and the personal and project skills you did not choose are hidden; your own Claude settings are not changed." },
    { backend: "Codex", limited: false, text: "Gets the chosen skills in each session, next to Codex's own built-in skills." },
    { backend: "AGY", limited: true, text: "Gets the chosen skills, but also always loads the 15 skills installed for all of Antigravity on this computer (brainstorming, diagnosing-superpowers, dispatching-parallel-agents and 12 more). AGY cannot hide them for one role." },
    { backend: "Codex checker", limited: true, text: "Runs without skills: `codex exec` cannot load a skill folder for one run, so the Checker column only applies when Claude Code or AGY checks." },
  ];
}

const row = (pack: string, name: string, description: string): SkillRow => ({
  id: `${pack}/${name}`,
  name,
  description,
  installed: true,
  whyOff: pack === "superpowers" ? (whyOff[name] ?? null) : null,
});

function installed(): boolean {
  return state.installed || !scenario().noSuperpowers;
}

function packs(): SkillPack[] {
  const superpowersPack: SkillPack = installed()
    ? { id: "superpowers", title: "Superpowers", source: "Claude Code plugin", version: "7.0.2", savedVersion: null, installed: true, skills: superpowers.map(([name, text]) => row("superpowers", name, text)) }
    : { id: "superpowers", title: "Superpowers", source: "Not installed on this computer", version: null, savedVersion: null, installed: false, skills: [] };
  const project: SkillPack = {
    id: "project",
    title: "This project",
    source: "This project's .claude/skills",
    version: null,
    savedVersion: null,
    installed: true,
    skills: [row("project", "project-rules", "Coding and research rules for this project. Read before writing code, configs or results.")],
  };
  return [superpowersPack, project];
}

function currentForm(): SkillsForm {
  if (state.form) return state.form;
  if (!installed()) return { lead: [rules], planner: [rules], substeps: [rules], checker: [] };
  return defaults;
}

export function skillsView(): SkillsView {
  const locked = scenario().skillsLocked ? "Cannot read the skills settings: configuration: [skills] lead: `brainstorming` is not a skill id like `superpowers/brainstorming`" : null;
  return {
    roles,
    packs: packs(),
    form: structuredClone(currentForm()),
    usingDefaults: state.form === null && !locked,
    locked,
    superpowersInstalled: installed(),
    backends: backends(),
    problems: [],
  };
}

export function saveSkills(form: SkillsForm): string {
  if (scenario().skillsLocked) throw "Not saved, so the file is not overwritten: cannot read the skills settings.";
  state.form = structuredClone(form);
  return "Saved. New agent sessions get these skills.";
}

export function installSuperpowers(): string {
  state.installed = true;
  return "Installed superpowers. Its skills are listed below.";
}
