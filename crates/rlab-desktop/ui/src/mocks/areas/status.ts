// Fake status-bar commands. A small settings model stands in for `.rlab/rlab.toml`, so a
// choice made in a popover shows up in the footer. `?status=<scenario>` in the URL picks
// the situation: working (default), attention, fallback, broken, done, unavailable,
// no-workflow, idle, no-project.
import type {
  AgentBadge,
  BackendChoice,
  CheckerBackendChoice,
  CheckerMenu,
  EffortChoice,
  EtaDetails,
  EtaRow,
  LeadMenu,
  ModelPreset,
  PermissionChoice,
  StatusBarView,
  WorkMenu,
} from "$lib/ipc/bindings";
import { handlers as agentHandlers } from "./agents";
import { changed } from "../changed";
import type { Handler } from "../install";

const scenario = new URLSearchParams(window.location.search).get("status") ?? "working";
const BROKEN = "expected `]`, found newline at line 3 column 8 in .rlab/rlab.toml";

const labels: Record<BackendChoice, string> = { claude: "Claude", codex: "Codex", agy: "AGY" };
const presets: Record<BackendChoice, ModelPreset[]> = {
  claude: [
    { id: "default", label: "Default" },
    { id: "fable", label: "Fable" },
    { id: "opus", label: "Opus" },
    { id: "sonnet", label: "Sonnet" },
    { id: "haiku", label: "Haiku" },
  ],
  codex: [
    { id: "", label: "Account default" },
    { id: "gpt-6.1-sol", label: "gpt-6.1-sol" },
  ],
  agy: [
    { id: "", label: "Default" },
    { id: "gemini-4-neon-high", label: "Gemini 4 Neon" },
    { id: "gemini-4-carbon-high", label: "Gemini 4 Carbon" },
    { id: "gemini-3.8-flash-high", label: "Gemini 3.8 Flash" },
    { id: "claude-opus-5-5-high", label: "Claude Opus 5.5" },
  ],
};

const settings = {
  runsOn: "claude" as BackendChoice,
  models: { claude: "opus", codex: "", agy: "" } as Record<BackendChoice, string>,
  lead: { claude: "", codex: "gpt-6.1-sol", agy: "" } as Record<BackendChoice, string>,
  substeps: { lead: "codex" } as Record<string, BackendChoice>,
  effort: "high" as EffortChoice,
  permission: "accept-edits" as PermissionChoice,
  checksOn: true,
  checker: { backend: "codex" as CheckerBackendChoice, model: "" },
};

const selected = scenario === "idle" ? null : { cardId: "r0010-smoke-run-and-vram-time", title: "Smoke run and VRAM/time budget" };
let fallback = scenario === "fallback";

function backendOf(agent: string | null): BackendChoice {
  const configured = (agent && settings.substeps[agent]) || settings.runsOn;
  return fallback && configured === "claude" ? "codex" : configured;
}

function modelLabel(backend: BackendChoice, agent: string | null): string {
  const own = agent === "lead" ? settings.lead[backend] : "";
  const model = own || settings.models[backend];
  if (backend === "codex") return model || "account default";
  if (backend === "claude") return model === "default" || !model ? "default model" : model;
  return model || "gemini-4-neon-high";
}

function badge(agent: string | null): AgentBadge {
  const backend = backendOf(agent);
  const running = agent === "lead";
  // As in Rust: with the settings unreadable, a stopped agent's backend and model are unknown.
  if (scenario === "broken" && !running) return { backend, backendLabel: "Unknown", model: "settings unreadable", origin: "configured" };
  return { backend, backendLabel: labels[backend], model: modelLabel(backend, agent), origin: agent === "lead" ? "running" : "configured" };
}

function workDetail(backend: BackendChoice): string {
  const permission = { "accept-edits": "accept edits", ask: "ask before edits", plan: "plan only", "skip-prompts": "skips all prompts" }[settings.permission];
  if (backend === "agy") return `${permission} · Antigravity sign-in`;
  const effort = `effort ${settings.effort === "xhigh" ? "extra high" : settings.effort}`;
  return backend === "codex" ? `${effort} · ${permission} · ChatGPT sign-in` : `${effort} · ${permission} · subscription`;
}

function checkerChip() {
  const { backend, model } = settings.checker;
  if (!settings.checksOn) return { label: "Off", detail: "substeps are not checked independently", warning: null };
  if (backend === "command") return { label: "Custom command", detail: null, warning: null };
  const fromConfig = backend === "codex" && !model;
  const label = `${labels[backend]} · ${model || (fromConfig ? "gpt-6.1-sol" : "default model")}`;
  const detail = fromConfig ? "Codex's own default · reasoning high · ChatGPT sign-in" : backend === "codex" ? "ChatGPT sign-in" : null;
  const warning = fromConfig
    ? "This model is Codex's own default, from ~/.codex/config.toml. Assay cannot tell whether your ChatGPT sign-in accepts it; if checks fail with “model not found”, choose a model here."
    : null;
  return { label, detail, warning };
}

const now = () => Math.floor(Date.now() / 1000);
const attention = scenario === "attention";

const rows: EtaRow[] = [
  { substep: "s3", title: "Smoke run and VRAM/time budget", standing: "working", minutesLeft: attention ? 5 : 25, source: "agent: waiting on the first epoch", overdue: attention },
  { substep: "s5", title: "Ablate the decorrelation term", standing: "checking", minutesLeft: 10, source: "being checked", overdue: false },
  { substep: "s6", title: "Layer-wise linear probe analysis", standing: attention ? "needs-you" : "ready", minutesLeft: 40, source: "plan ×1.4", overdue: false },
  { substep: "s4", title: "Full ConvNet reproduction on STL-10 with the paper's augmentation schedule", standing: "waiting", minutesLeft: 150, source: "plan ×1.4", overdue: false },
  { substep: "s7", title: "Write up the reproduction report", standing: "waiting", minutesLeft: 35, source: "like a typical finished substep", overdue: false },
  ...Array.from({ length: 9 }, (_, index): EtaRow => ({ substep: `s${10 + index}`, title: `Sweep seed ${index + 1}`, standing: "waiting", minutesLeft: null, source: "no estimate yet", overdue: false })),
];

function etaDetails(): EtaDetails {
  if (scenario === "unavailable") return { state: "unavailable", error: "Cannot read the substeps' traces: research/cards/r0010/trace.jsonl line 41 is not JSON", minutesLeft: 0, finishUnix: 0, assumptions: [], rows: [] };
  if (scenario === "done") return { state: "done", error: null, minutesLeft: 0, finishUnix: 0, assumptions: [], rows: [] };
  const assumptions = ["Runs the remaining substeps in order of their prerequisites, up to 2 at once."];
  if (attention) assumptions.push("1 substep is waiting on you: it assumes you answer now.");
  assumptions.push("9 substeps have no estimate yet and are left out, so it can only take longer.");
  assumptions.push("Finished substeps took 1.4× their planned time, so plan estimates are scaled to match.");
  return { state: "running", error: null, minutesLeft: 200, finishUnix: now() + 200 * 60, assumptions, rows };
}

function statusBar(): StatusBarView {
  const eta = etaDetails();
  const work = badge(selected?.cardId ?? null);
  return {
    hasProject: scenario !== "no-project",
    eta: scenario === "no-workflow" ? null : { state: eta.state, minutesLeft: eta.minutesLeft, atLeast: eta.state === "running", finishUnix: eta.finishUnix, needsAttention: attention },
    fallback: fallback ? { text: "Running on Codex until Claude resets at 17:05", backTo: "Claude" } : null,
    settingsError: scenario === "broken" ? BROKEN : null,
    work: { badge: work, runningSummary: selected ? null : "2 on Claude · 1 on Codex", detail: workDetail(work.backend), scope: selected?.title ?? "all substeps" },
    lead: badge("lead"),
    checker: { backend: settings.checksOn ? settings.checker.backend : settings.checker.backend, enabled: scenario === "broken" ? null : settings.checksOn, ...checkerChip() },
    usage: { fiveHour: attention ? 0.93 : 0.42, sevenDay: 0.18 },
  };
}

const blocked = () => (scenario === "broken" ? `Assay cannot read the project settings, so nothing here can be changed until the file is fixed: ${BROKEN}` : null);
const picker = (list: ModelPreset[], current: string) => ({ presets: list, current, currentIsPreset: list.some((preset) => preset.id === current) });

function workMenu(): WorkMenu {
  const backend = backendOf(selected?.cardId ?? null);
  return {
    blocked: blocked(),
    backends: (Object.keys(labels) as BackendChoice[]).map((id) => ({ id, label: labels[id] })),
    substep: selected ? { ...selected, backend, pendingSwitch: settings.substeps[selected.cardId] === "agy" ? "Switches to AGY when this turn ends" : null, working: true } : null,
    projectBackend: settings.runsOn,
    modelBackend: backend,
    modelBackendLabel: labels[backend],
    model: picker(presets[backend], settings.models[backend]),
    efforts: backend === "agy" ? [] : (["default", "low", "medium", "high", "xhigh", "max"] as EffortChoice[]).map((id) => ({ id, label: id === "xhigh" ? "Extra high" : id.charAt(0).toUpperCase() + id.slice(1) })),
    effort: settings.effort,
    permissions: [
      { id: "accept-edits", label: "Accept edits", hint: "Edits files freely, asks before other actions", confirm: null },
      { id: "ask", label: "Ask before edits", hint: "Asks you before every edit", confirm: null },
      { id: "plan", label: "Plan only", hint: "Reads and plans, changes nothing", confirm: null },
      {
        id: "skip-prompts",
        label: "Skip all prompts",
        hint: "Never asks; use with care",
        confirm: "Every agent started from now on will run commands, edit and delete files without asking you.",
      },
    ],
    permission: settings.permission,
  };
}

function leadMenu(): LeadMenu {
  const backend = backendOf("lead");
  const list = [{ id: "", label: "Same as work" }, ...presets[backend].filter((preset) => preset.id && preset.id !== "default")];
  return {
    blocked: blocked(),
    backends: (Object.keys(labels) as BackendChoice[]).map((id) => ({ id, label: labels[id] })),
    backend,
    backendLabel: labels[backend],
    model: picker(list, settings.lead[backend]),
    workModel: modelLabel(backend, null),
  };
}

function checkerMenu(): CheckerMenu {
  const { backend, model } = settings.checker;
  const chip = checkerChip();
  const models: Record<CheckerBackendChoice, BackendChoice | null> = { codex: "codex", claude: "claude", agy: "agy", command: null };
  const own = models[backend];
  return {
    blocked: blocked(),
    enabled: scenario === "broken" ? null : settings.checksOn,
    name: "codex",
    backends: [
      { id: "codex", label: "Codex" },
      { id: "claude", label: "Claude" },
      { id: "agy", label: "AGY" },
      { id: "command", label: "Custom command" },
    ],
    backend,
    model: own ? picker(presets[own], model) : null,
    summary: settings.checksOn ? chip.label : `${labels[own ?? "codex"]} · ${model || "default model"}`,
    detail: chip.detail,
    warning: chip.warning,
  };
}

/** Run a fake edit: refuse when the settings are broken, else change and announce. */
function edit(change: () => void): null {
  if (scenario === "broken") throw `Cannot change the settings: ${BROKEN}`;
  change();
  changed();
  return null;
}

/** Model changes the fake app received, for browser tests. */
const modelSwitches: { backend: string; model: string; now: boolean }[] = [];
(window as unknown as { modelSwitches: typeof modelSwitches }).modelSwitches = modelSwitches;

export const handlers: Record<string, Handler> = {
  status_bar: statusBar,
  work_menu: workMenu,
  lead_menu: leadMenu,
  checker_menu: checkerMenu,
  eta_details: etaDetails,
  set_substep_backend: (args) => {
    const { cardId, backend } = args;
    const result = edit(() => (settings.substeps[cardId as string] = backend as BackendChoice));
    agentHandlers.set_substep_backend?.(args);
    return result;
  },
  set_project_backend: ({ backend }) => edit(() => (settings.runsOn = backend as BackendChoice)),
  set_work_model: ({ backend, model, now }) =>
    edit(() => {
      settings.models[backend as BackendChoice] = (model as string).trim();
      modelSwitches.push({ backend: backend as string, model: (model as string).trim(), now: now as boolean });
    }),
  set_work_effort: ({ effort }) => edit(() => (settings.effort = effort as EffortChoice)),
  set_permission_mode: ({ mode }) => edit(() => (settings.permission = mode as PermissionChoice)),
  set_lead_backend: ({ backend }) => edit(() => (settings.substeps.lead = backend as BackendChoice)),
  set_lead_model: ({ backend, model }) => edit(() => (settings.lead[backend as BackendChoice] = (model as string).trim())),
  set_checks_enabled: ({ enabled }) => edit(() => (settings.checksOn = enabled as boolean)),
  set_checker_backend: ({ backend }) =>
    edit(() => {
      const target = backend as CheckerBackendChoice;
      if (target !== settings.checker.backend) settings.checker.model = "";
      settings.checker.backend = target;
    }),
  set_checker_model: ({ model }) => edit(() => (settings.checker.model = (model as string).trim())),
  end_fallback: () => edit(() => (fallback = false)),
};
