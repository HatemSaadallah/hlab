// Fake create-area commands. `?create=<scenario>` picks the starting state:
// busy (default: a running workflow), empty, none (no project), interrupted, blocked.
// `?plan=planning` shows a planner that has not proposed anything yet, `?plan=stopped` one
// whose agent stopped before proposing, `?plan=revising` a plan the planner is revising.
// `?plan=revision` shows a proposed change to the running workflow instead,
// `?plan=revision-drafting` one not drafted yet, `?plan=revision-problem` one that no
// longer fits the workflow. `?create=revising` has a change being drafted.
import type { Attachment, CreateStatus, PlannerStatus, PlanReview, ProposedPlan, ProposedRevision, ProjectChoices, SetupQuestion } from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";
import { proposedPlan } from "./create/plan";
import { proposedRevision } from "./create/revision";

const params = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const scenario = params.get("create") ?? "busy";

const REVISION_PLANNER = "f0021-change-rewrite-finished-code";
const REVISING_BLOCKED = "A change is already being drafted: “Change: rewrite finished code as notebooks”. Approve or discard it before asking for another.";

const status: CreateStatus = {
  root: "/data/neuroscience-project",
  hasProject: scenario !== "none",
  emptyProject: scenario === "empty",
  workflow: scenario === "busy" || scenario === "interrupted" || scenario === "revising" ? "Reproduce LPL on STL-10" : null,
  workflowRunning: scenario === "busy" || scenario === "interrupted" || scenario === "revising",
  planBlocked: scenario === "blocked" ? "“Reproduce LPL on STL-10” is still being planned. Approve or discard that plan before starting another." : null,
  reviseBlocked: scenario === "busy" || scenario === "interrupted" ? null : scenario === "revising" ? REVISING_BLOCKED : "There is no approved workflow to change yet. Plan one from a prompt first.",
  revising: scenario === "revising" ? REVISION_PLANNER : null,
  workflowRevision: scenario === "busy" || scenario === "interrupted" || scenario === "revising" ? 1 : null,
  activeAgents: 3,
  interrupted:
    scenario === "interrupted"
      ? [
          { cardId: "r0010-smoke-run-and-vram-time", title: "Smoke run and VRAM/time budget" },
          { cardId: "r0013-ablate-decorrelation", title: "Ablate the decorrelation term" },
          { cardId: "lead", title: "The lead" },
        ]
      : [],
};

const choices: ProjectChoices = {
  suggestedFolder: "~/research/new-project",
  recent: [
    { path: "/data/neuroscience-project", name: "neuroscience-project" },
    { path: "/home/researcher/research/lpl-cifar", name: "LPL on CIFAR-10" },
    { path: "/home/researcher/research/vit-probing", name: "ViT probing" },
  ],
};

const planScenario = params.get("plan");
const isRevision = planScenario?.startsWith("revision") ?? false;
let plan: ProposedPlan | null = planScenario === "planning" || planScenario === "stopped" || planScenario === "waiting" || isRevision ? null : proposedPlan();
let revision: ProposedRevision | null = null;
if (planScenario === "revision") revision = proposedRevision();
if (planScenario === "revision-problem") revision = { ...proposedRevision(), problem: "Give every substep of the approved workflow a verdict; missing: ablate." };
let plannerRunning = planScenario !== "stopped";

const PLANNING: PlannerStatus = {
  state: "working",
  headline: "Planning",
  detail: "The planner is reading your request and the project. Its proposed workflow appears here for you to review. Nothing runs until you approve it.",
};
const IDLE: PlannerStatus = {
  state: "waiting-for-you",
  headline: "The planner is waiting for you",
  detail: "It ended its turn without proposing a workflow. Reply in the chat to tell it what to change or to carry on.",
};
const DRAFTING: PlannerStatus = {
  state: "working",
  headline: "Drafting the change",
  detail: "The planner is reading your request and the project. Its proposed change appears here as a diff of the workflow. Nothing changes until you approve it.",
};
const STOPPED: PlannerStatus = {
  state: "stopped",
  headline: "The planner stopped before proposing a plan",
  detail: "Start it again to have it draft the workflow, or discard this plan.",
};
let planner: PlannerStatus = planScenario === "stopped" ? STOPPED : planScenario === "planning" || planScenario === "revising" ? PLANNING : IDLE;
if (planScenario === "revision-drafting") planner = DRAFTING;

/** Folders the fake picker and recent list treat as holding files but no project. */
const WITH_FILES = new Set(["/home/researcher/code/lpl-scripts", "/home/researcher/research/vit-probing"]);

function question(folder: string): SetupQuestion {
  return {
    folder,
    title: `Set up a research project in “${folder.split("/").pop()}”?`,
    detail: `Assay adds research/, .rlab/, src/, tests/, pyproject.toml and .gitignore to ${folder}, and leaves the files already there as they are. It then makes the folder a git repository and commits the 14 files already there (apart from data/, models/, artifacts/ and .venv/), with the new project files, as the first commit.`,
  };
}

function open(folder: string) {
  Object.assign(status, { root: folder, hasProject: true, emptyProject: true, workflow: null, workflowRunning: false, planBlocked: null });
}

/** What the last few commands were asked, for the e2e tests to check. */
export const calls: { command: string; args: Record<string, unknown> }[] = [];
if (typeof window !== "undefined") (window as unknown as { createCalls: typeof calls }).createCalls = calls;

function record(command: string, args: Record<string, unknown>) {
  calls.push({ command, args });
}

function done(): null {
  changed();
  return null;
}

const IMAGE = /\.(avif|bmp|gif|jpe?g|png|svg|tiff?|webp)$/i;

function describe(paths: string[]): Attachment[] {
  return [...new Set(paths)].map((path) => ({ path, name: path.split("/").pop() ?? path, kind: IMAGE.test(path) ? "image" : "file" }));
}

export const handlers: Record<string, Handler> = {
  create_status: () => status,
  project_choices: () => choices,
  create_project: ({ folder, confirmed }) => {
    record("create_project", { folder, confirmed });
    const typed = String(folder).trim();
    if (!typed) throw "Enter the folder path for the new project.";
    if (typed === "~/research" || typed === "~/research/") throw "~/research is where your projects go. Add a name for the new project's folder, such as ~/research/my-project.";
    if (typed === "/data/neuroscience-project") throw "That folder already contains a research project. Open it instead.";
    if (WITH_FILES.has(typed) && !confirmed) return question(typed);
    open(typed);
    done();
    return null;
  },
  open_folder: ({ folder }) => {
    record("open_folder", { folder });
    const picked = String(folder);
    if (WITH_FILES.has(picked)) return question(picked);
    Object.assign(status, { root: picked, hasProject: true, emptyProject: false });
    done();
    return null;
  },
  describe_attachments: ({ paths }) => describe(paths as string[]),
  create_plan: ({ prompt, attachments }) => {
    record("create_plan", { prompt, attachments });
    if (String(prompt).trim() === "" && (attachments as string[]).length === 0) throw "Enter a prompt for the plan.";
    Object.assign(status, { emptyProject: false, planBlocked: "“New plan” is still being planned. Approve or discard that plan before starting another." });
    return done();
  },
  plan_review: (): PlanReview => ({ plan, plannerRunning, planner, isRevision, revision }),
  start_revision: ({ request }) => {
    record("start_revision", { request });
    if (String(request).trim() === "") throw "Say what should change in the workflow.";
    Object.assign(status, { revising: REVISION_PLANNER, reviseBlocked: REVISING_BLOCKED });
    return done();
  },
  approve_revision: ({ plannerId, draft }) => {
    record("approve_revision", { plannerId, draft });
    revision = null;
    Object.assign(status, { revising: null, reviseBlocked: null, workflowRevision: 2 });
    return done();
  },
  cancel_obsolete_run: ({ cardId, run }) => {
    record("cancel_obsolete_run", { cardId, run });
    if (revision) revision = { ...revision, obsoleteRuns: revision.obsoleteRuns.filter((known) => known.run !== run) };
    changed();
    return `Cancelled run ${String(run)}.`;
  },
  restart_planner: ({ plannerId }) => {
    record("restart_planner", { plannerId });
    plannerRunning = true;
    planner = PLANNING;
    return done();
  },
  approve_plan: ({ plannerId, revision }) => {
    record("approve_plan", { plannerId, revision });
    status.workflow = plan?.title ?? null;
    status.planBlocked = null;
    return done();
  },
  discard_plan: ({ plannerId }) => {
    record("discard_plan", { plannerId });
    plan = null;
    revision = null;
    Object.assign(status, { revising: null, reviseBlocked: status.workflow ? null : status.reviseBlocked });
    plannerRunning = false;
    planner = STOPPED;
    status.planBlocked = null;
    return done();
  },
  send_plan_note: ({ plannerId, steps, note }) => {
    record("send_plan_note", { plannerId, steps, note });
    if (String(note).trim() === "") throw "Write a note before sending it.";
    return done();
  },
  resume_interrupted: ({ cardIds }) => {
    record("resume_interrupted", { cardIds });
    const resumed = new Set(cardIds as string[]);
    status.interrupted = status.interrupted.filter((agent) => !resumed.has(agent.cardId));
    return done();
  },
  dismiss_interrupted: () => {
    record("dismiss_interrupted", {});
    status.interrupted = [];
    return done();
  },
  resume_all_agents: () => {
    record("resume_all_agents", {});
    changed();
    return "Resumed 2 agents. 1 more waits because Codex is at the usage limit.";
  },
  stop_all_agents: () => {
    record("stop_all_agents", {});
    const live = status.activeAgents;
    status.activeAgents = 0;
    changed();
    return live === 1 ? "Stopped 1 agent." : `Stopped ${live} agents.`;
  },
  abandon_workflow: () => {
    record("abandon_workflow", {});
    status.workflowRunning = false;
    return done();
  },
  about_rlab: () => "Assay 0.2.0: a studio for running coding agents on AI research.",
  quit_app: () => {
    record("quit_app", {});
    return null;
  },
  "plugin:dialog|open": ({ options }) => {
    const picked = options as { directory?: boolean; multiple?: boolean };
    record("dialog_open", { options });
    if (picked.directory) return "/home/researcher/research/lpl-stl10";
    return ["/home/researcher/papers/lpl-2023.pdf", "/home/researcher/figures/table2.png"];
  },
};
