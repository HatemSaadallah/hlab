// Fake settings, accounts and appearance commands. A test can pick a scenario before the
// page loads: `window.__settingsScenario = { noProject: true, locked: true, noUsage: true,
// brokenPersonal: true }`.
import type { AccountRow, AgentForm, CheckerForm, RunsOn, SettingsView, SkillsForm, TomlProblem } from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";
import { appearanceHandlers } from "./settings/appearance";
import { installSuperpowers, saveSkills, skillsView } from "./settings/skills";

type Scenario = { noProject?: boolean; locked?: boolean; noUsage?: boolean; brokenPersonal?: boolean };
const scenario = (): Scenario => (globalThis as { __settingsScenario?: Scenario }).__settingsScenario ?? {};
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

const root = "/home/researcher/neuroscience-project";
const state = {
  name: "LPL grid cells",
  agent: {
    runsOn: "claude", model: "opus", codexModel: "", agyModel: "", effort: "high", permissionMode: "accept-edits",
    maxSessions: 2, useApiKey: false, apiKeyCommand: "",
  } as AgentForm,
  checker: { program: "codex", model: "gpt-6.1-sol" } as CheckerForm,
  checksOn: true,
  planReview: true,
  mcp: '{\n  "filesystem": {\n    "command": "npx",\n    "args": ["-y", "@modelcontextprotocol/server-filesystem", "."]\n  }\n}',
  config: "",
  projectTargets: '[targets.cluster]\nkind = "slurm"\nhost = "login.hpc.uni.edu"\nworkdir = "/scratch/researcher/rlab"\ngres = "gpu:a100:1"\ntime = "04:00:00"\n',
  personalTargets: "",
  accounts: [
    { backend: "claude", name: "Claude Code", state: "signed-in", headline: "researcher@uni.edu", detail: "Neuro Lab · max_5x · claude.ai", canSignIn: true },
    { backend: "codex", name: "Codex", state: "signed-in", headline: "researcher@uni.edu", detail: "ChatGPT edu", canSignIn: true },
    { backend: "agy", name: "AGY", state: "unavailable", headline: "Unavailable: AGY CLI unavailable: No such file or directory (os error 2)", detail: null, canSignIn: false },
  ] as AccountRow[],
};

function renderConfig() {
  const agent = state.agent;
  state.config = [
    "# Project settings for rlab. Comments are kept when Assay saves.",
    "[project]",
    `name = "${state.name}"`,
    "",
    "[agents]",
    `runs_on = "${agent.runsOn}"`,
    `model = "${agent.model}"`,
    `effort = "${agent.effort}"`,
    `max_sessions = ${agent.maxSessions}`,
    "",
    "[check]",
    `enabled = ${state.checksOn}`,
    `plan_review = ${state.planReview}`,
    'checkers = ["codex"]',
    "",
    "[checkers.codex]",
    `backend = "${state.checker.program}"`,
    `model = "${state.checker.model}"`,
    "",
  ].join("\n");
}
renderConfig();

const choice = <T>(value: T, label: string, hint = "") => ({ value, label, hint });

function view(): SettingsView {
  const noProject = scenario().noProject;
  const locked = scenario().locked ? "Cannot read the agent settings: .rlab/rlab.toml: TOML parse error at line 5, column 9" : null;
  const personalProblem = scenario().brokenPersonal
    ? "Cannot read your personal settings in /home/researcher/.config/rlab/agent.json: EOF while parsing an object at line 3 column 0. Fix or remove the file; Assay does not save over it."
    : null;
  return {
    project: noProject ? null : { root, name: state.name, folderName: "neuroscience-project", config: { path: `${root}/.rlab/rlab.toml`, text: state.config, exists: true } },
    agent: {
      form: { ...state.agent },
      locked,
      prefsPath: "/home/researcher/.config/rlab/agent.json",
      personalProblem,
      choices: {
        backends: [choice<RunsOn>("claude", "Claude Code", "Uses your Claude subscription or an Anthropic API key."), choice<RunsOn>("codex", "Codex", "Uses your ChatGPT sign-in."), choice<RunsOn>("agy", "AGY", "Uses Antigravity CLI. It has no effort setting.")],
        claudeModels: ["default", "fable", "opus", "sonnet", "haiku"].map((id) => choice(id, id === "default" ? "Default" : id[0]!.toUpperCase() + id.slice(1))),
        efforts: (["default", "low", "medium", "high", "xhigh", "max"] as const).map((id) => choice(id, id === "xhigh" ? "Extra high" : id[0]!.toUpperCase() + id.slice(1), id === "high" ? "More reasoning; uses more of your usage limit." : "")),
        permissions: [choice("accept-edits" as const, "Accept edits", "Edits files freely; asks before other commands."), choice("ask" as const, "Ask before edits", "Asks you before every edit."), choice("plan" as const, "Plan only", "Reads and plans, but changes nothing."), choice("bypass-permissions" as const, "Skip all prompts", "Never asks. Questions and remote runs still reach you.")],
        maxSessions: 8,
      },
    },
    checker: noProject ? null : {
      checks: locked ? "unreadable" : state.checksOn ? "on" : "off",
      planReview: state.planReview,
      name: "codex",
      form: { ...state.checker },
      programs: [choice("codex" as const, "Codex CLI", "A second opinion from a different model family."), choice("claude" as const, "Claude Code", "Claude Code reviews the work in a fresh session."), choice("agy" as const, "AGY CLI", "Antigravity CLI reviews the work."), choice("command" as const, "Custom command", "Your own script, set up in .rlab/rlab.toml.")],
      problem: null,
    },
    skills: noProject ? null : skillsView(),
    mcp: { text: state.mcp, preview: preview(JSON.parse(state.mcp) as Record<string, unknown>), card: "r0010-smoke-run-and-vram-time", locked: personalProblem },
    targets: {
      project: noProject ? null : { path: `${root}/research/targets.toml`, text: state.projectTargets, exists: true },
      personal: { path: "/home/researcher/.config/rlab/targets.toml", text: state.personalTargets, exists: state.personalTargets !== "" },
    },
    problems: [locked, personalProblem].filter((problem) => problem !== null),
  };
}

function preview(servers: Record<string, unknown>): string {
  const rlab = { command: "/usr/bin/rlab", args: ["mcp"], env: { RLAB_PROJECT: root, RLAB_CARD: "r0010-smoke-run-and-vram-time" } };
  return JSON.stringify({ mcpServers: { ...servers, rlab } }, null, 2);
}

function mcpProblem(text: string): string | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch (err) {
    return `Invalid MCP JSON: ${(err as Error).message}`;
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return "Invalid MCP JSON: expected a map";
  for (const [name, server] of Object.entries(parsed)) {
    if (!name.trim() || name === "rlab") return `MCP server name \`${name}\` is empty or reserved.`;
    const entry = server as Record<string, unknown>;
    if (typeof entry !== "object" || (typeof entry.command !== "string" && typeof entry.url !== "string")) {
      return `MCP server \`${name}\` needs an object with a string \`command\` or \`url\`.`;
    }
  }
  return null;
}

function tomlProblem(text: string): TomlProblem | null {
  const lines = text.split("\n");
  for (const [index, line] of lines.entries()) {
    const trimmed = line.trim();
    if (trimmed.startsWith("[") && !trimmed.endsWith("]")) return { message: "unclosed table, expected `]`", line: index + 1 };
    if (/^[\w.-]+\s*=\s*$/.test(trimmed)) return { message: "string values must be quoted, expected literal string", line: index + 1 };
  }
  return null;
}

async function saved(message: string) {
  await wait(250);
  changed();
  return message;
}

function fail(message: string): never {
  throw message;
}

export const handlers: Record<string, Handler> = {
  settings_load: async () => {
    await wait(120);
    return view();
  },
  settings_usage: () => (scenario().noUsage ? null : { state: "allowed", fiveHour: 0.42, sevenDay: 0.81, resetsAt: Date.now() / 1000 + 3 * 3600 + 20 * 60 }),
  settings_check_agent: ({ form }) => {
    const agent = form as AgentForm;
    return {
      model: agent.model.trim() ? null : "Enter a model alias or model ID.",
      apiKeyCommand: agent.useApiKey && !agent.apiKeyCommand.trim() ? "Set a personal API-key helper command before selecting API billing." : null,
    };
  },
  settings_save_agent: ({ form }) => {
    state.agent = { ...(form as AgentForm), model: (form as AgentForm).model.trim() };
    renderConfig();
    return saved("Saved. New agent sessions will use these settings.");
  },
  settings_set_checks_enabled: ({ enabled }) => {
    state.checksOn = enabled as boolean;
    renderConfig();
    return saved(enabled ? "Independent checks are on. Each substep is checked before it counts as done." : "Independent checks are off. Substeps count as done without a check.");
  },
  settings_set_plan_review: ({ on }) => {
    state.planReview = on as boolean;
    renderConfig();
    return saved(on ? "Plans are reviewed before full runs. A failed review holds the run until the plan is fixed." : "Full runs start without a plan review.");
  },
  settings_save_checker: ({ form }) => {
    const next = form as CheckerForm;
    state.checker = next;
    renderConfig();
    const labels: Record<CheckerForm["program"], string> = {
      codex: "Codex CLI",
      claude: "Claude Code",
      agy: "AGY CLI",
      command: "Custom command",
    };
    return saved(`Saved ${labels[next.program]} as the core checker.`);
  },
  settings_save_skills: ({ form }) => saved(saveSkills(form as SkillsForm)),
  settings_install_superpowers: async () => {
    await wait(900);
    return saved(installSuperpowers());
  },
  settings_check_mcp: ({ text }) => {
    const problem = mcpProblem(text as string);
    return { problem, preview: problem ? null : preview(JSON.parse(text as string) as Record<string, unknown>) };
  },
  settings_save_mcp: ({ text }) => {
    const problem = mcpProblem(text as string);
    if (problem) fail(problem);
    state.mcp = text as string;
    return saved("Saved your MCP servers. New Claude Code sessions will include them.");
  },
  settings_check_project_config: ({ text }) => tomlProblem(text as string),
  settings_check_targets: ({ text }) => tomlProblem(text as string),
  settings_check_project_name: ({ name }) => ((name as string).trim() ? null : "Project name cannot be empty."),
  settings_save_project_name: ({ name }) => {
    state.name = (name as string).trim();
    renderConfig();
    return saved("Saved the project name. The folder keeps its name.");
  },
  settings_save_project_config: ({ text }) => {
    state.config = text as string;
    const model = /^model = "(.*)"$/m.exec(state.config)?.[1];
    if (model !== undefined) state.agent = { ...state.agent, model };
    return saved("Saved the project config. The other tabs now show what it says.");
  },
  settings_save_targets: ({ scope, text }) => {
    if (scope === "project") state.projectTargets = text as string;
    else state.personalTargets = text as string;
    return saved(scope === "project" ? "Saved the project's compute targets." : "Saved your personal compute targets.");
  },
  settings_accounts: async () => {
    await wait(450);
    return state.accounts;
  },
  settings_refresh_account: async ({ backend }) => {
    await wait(300);
    const row = state.accounts.find((account) => account.backend === backend)!;
    return { row, message: row.state === "unavailable" ? row.headline : `Refreshed the ${row.name} account.` };
  },
  settings_log_in: ({ backend }) => `${backend === "claude" ? "Claude" : "Codex"} sign-in started. Complete the browser flow, then click Refresh.`,
  settings_log_out: async ({ backend }) => {
    await wait(200);
    const row = state.accounts.find((account) => account.backend === backend)!;
    Object.assign(row, { state: "signed-out", headline: "Not signed in", detail: null });
    return { row: { ...row }, message: `Logged out of ${row.name}.` };
  },
  ...appearanceHandlers,
};

