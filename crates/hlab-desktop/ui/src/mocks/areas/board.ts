// Fake board and playbook for browser tests. The selection lives in the shell's mock
// (`select_card`), so this reads it from there. `?board=<scenario>` picks another state:
// no-project, no-workflow, planner, discarded (a discarded plan still selected), task, slow,
// error, revising (a change to the running workflow is being drafted).
import type {
  BoardCard,
  BoardGroup,
  BoardSubstep,
  BoardView,
  GraphEdge,
  GraphTile,
  Overview,
  PlaybookStep,
  PlaybookView,
  StatusGroup,
  StepEta,
  SubstepState,
} from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";
import { handlers as shell } from "./shell";

type Substep = { id: string; card: string; title: string; status: SubstepState; label: string; deps: string[]; column: number; row: number; activity?: string; backend?: string; summary?: string };

const majors: { id: string; title: string; substeps: Substep[] }[] = [
  {
    id: "setup",
    title: "Set up",
    substeps: [
      { id: "data", card: "r0008-data-pipeline", title: "STL-10 data pipeline and augmentations", status: "done", label: "Done", deps: [], column: 0, row: 0 },
      { id: "impl", card: "r0009-lpl-convnet-implementation", title: "LPL ConvNet implementation", status: "done", label: "Done", deps: ["data"], column: 1, row: 0 },
    ],
  },
  {
    id: "experiments",
    title: "Experiments",
    substeps: [
      {
        id: "smoke",
        card: "r0010-smoke-run-and-vram-time",
        title: "Smoke run and VRAM/time budget",
        status: "working",
        label: "Working",
        deps: ["impl"],
        column: 2,
        row: 0,
        activity: "Running pytest tests/test_lpl.py",
        summary: "Train for 200 steps on one GPU, record peak VRAM and seconds per step, and check the loss falls.",
      },
      { id: "ablate", card: "r0013-ablate-decorrelation", title: "Ablate the decorrelation term", status: "checking", label: "Being checked", deps: ["impl"], column: 2, row: 1 },
      { id: "full", card: "r0011-full-convnet-reproduction", title: "Full ConvNet reproduction", status: "waiting", label: "Waiting on prerequisites", deps: ["smoke"], column: 3, row: 0, backend: "Codex" },
    ],
  },
  {
    id: "analysis",
    title: "Analysis",
    substeps: [
      { id: "probe", card: "r0012-layer-probe-analysis", title: "Layer-wise linear probe analysis", status: "needs-you", label: "Needs you", deps: ["impl"], column: 2, row: 2 },
      { id: "write", card: "r0014-write-up", title: "Write up the results", status: "waiting", label: "Waiting on prerequisites", deps: ["full", "ablate", "probe"], column: 4, row: 1 },
    ],
  },
];

const workflowTitle = "Reproduce Latent Predictive Learning on STL-10";
const summary =
  "Reproduce the layer-local LPL rule from Halvagal & Zenke (2023) on a small ConvNet, check its representations with linear probes, and measure what the decorrelation term contributes.";

const prior: BoardCard = { cardId: "r0003-baseline-resnet", title: "Baseline ResNet-18 on STL-10", role: "prior-task", agent: "none", activity: null };
const planner: BoardCard = { cardId: "r0015-plan-imagenet", title: "Scale LPL to ImageNet-100", role: "planning", agent: "working", activity: "Reading research/notes/lpl.md" };
const revising: BoardCard = { cardId: "f0021-change-rewrite-finished-code", title: "Change: rewrite finished code as notebooks", role: "revising", agent: "idle", activity: null };

const groupOf: Record<SubstepState, StatusGroup> = {
  "needs-you": "attention",
  paused: "attention",
  blocked: "attention",
  working: "active",
  checking: "active",
  queued: "active",
  ready: "upcoming",
  waiting: "upcoming",
  "out-of-date": "upcoming",
  done: "finished",
  abandoned: "finished",
};

const TILE = { width: 208, height: 80, padding: 20, column: 272, row: 98 };
const positions: Record<string, { x: number; y: number }> = {};
const openSteps: Record<string, string | null> = {};

const scenario = () => new URLSearchParams(location.search).get("board") ?? "";
const allSubsteps = () => majors.flatMap((major) => major.substeps);

function selected(): string | null {
  if (scenario() === "planner") return planner.cardId;
  if (scenario() === "revising") return revising.cardId;
  if (scenario() === "task") return prior.cardId;
  if (scenario() === "no-workflow") return null;
  const overview = shell.overview?.({}) as Overview | undefined;
  return overview?.selectedCard ?? null;
}

/** Each unfinished substep's own ETA, as the Rust side works it out. */
function etaOf(step: Substep): StepEta | null {
  const now = Math.floor(Date.now() / 1000);
  const minutes: Partial<Record<SubstepState, number>> = { working: 25, "needs-you": 15, checking: 3, ready: 40, queued: 40, waiting: 90 };
  const left = minutes[step.status];
  if (left === undefined) return null;
  const waits = step.status === "waiting" ? 45 : 0;
  return {
    minutesLeft: left,
    finishUnix: now + (waits + left) * 60,
    overdue: false,
    source: step.status === "working" ? "its agent's estimate" : step.status === "checking" ? "being checked" : "the plan's estimate",
  };
}

function row(step: Substep): BoardSubstep {
  return {
    substepId: step.id,
    cardId: step.card,
    title: step.title,
    status: step.status,
    statusLabel: step.label,
    group: groupOf[step.status],
    activity: step.activity ?? null,
    backend: step.backend ?? null,
    eta: etaOf(step),
    tokens: step.status === "done" ? { label: "1.4M", detail: "120k in · 1.2M cached · 45k out", total: 1_365_000 } : null,
  };
}

function board(): BoardView {
  if (scenario() === "no-project") return { hasProject: false, workflow: null, others: [], selectedCard: null };
  if (scenario() === "no-workflow") return { hasProject: true, workflow: null, others: [prior], selectedCard: null };
  if (scenario() === "planner") return { hasProject: true, workflow: null, others: [planner, prior], selectedCard: planner.cardId };
  if (scenario() === "discarded") return { hasProject: true, workflow: null, others: [prior], selectedCard: planner.cardId };
  const groups: BoardGroup[] = majors.map((major, index) => ({
    id: major.id,
    title: major.title,
    index,
    done: major.substeps.filter((step) => step.status === "done").length,
    substeps: major.substeps.map(row),
  }));
  const steps = allSubsteps();
  return {
    hasProject: true,
    workflow: {
      title: workflowTitle,
      summary,
      summaryPreview: `${summary.slice(0, 119).trimEnd()}…`,
      done: steps.filter((step) => step.status === "done").length,
      total: steps.length,
      groups,
      revision: 1,
    },
    others: scenario() === "revising" ? [revising, prior] : [prior],
    selectedCard: selected(),
  };
}

function tile(step: Substep, major: number, current: string | null): GraphTile {
  const at = positions[step.id] ?? { x: TILE.padding + step.column * TILE.column, y: TILE.padding + step.row * TILE.row };
  return { substepId: step.id, cardId: step.card, title: step.title, major, ...at, status: step.status, statusLabel: step.label, selected: step.card === current, eta: etaOf(step) };
}

function graph(current: string | null) {
  const tiles = majors.flatMap((major, index) => major.substeps.map((step) => tile(step, index, current)));
  const live = new Set<SubstepState>(["working", "ready", "needs-you"]);
  const edges: GraphEdge[] = allSubsteps().flatMap((step) => step.deps.map((dep) => ({ from: dep, to: step.id, live: live.has(step.status) })));
  const width = Math.max(...tiles.map((t) => t.x)) + TILE.width + TILE.padding;
  const height = Math.max(...tiles.map((t) => t.y)) + TILE.height + TILE.padding;
  return {
    width,
    height,
    tileWidth: TILE.width,
    tileHeight: TILE.height,
    padding: TILE.padding,
    tiles,
    edges,
    majors: majors.map((major, index) => ({ index, title: major.title })),
    customLayout: Object.keys(positions).length > 0,
  };
}

function stepsFor(status: SubstepState | "prior"): PlaybookStep[] {
  const workDone = status === "done" || status === "checking" || status === "prior";
  return [
    { stepId: "work", title: "Do the work", kind: "work", state: workDone ? "done" : status === "needs-you" ? "needs-you" : status === "waiting" ? "pending" : "active", stateLabel: workDone ? "Done" : status === "needs-you" ? "Needs you" : status === "waiting" ? "Not started" : "Current step", eventCount: workDone ? 14 : 6, tokens: workDone ? { label: "1.2M", detail: "100k in · 1.1M cached · 40k out", total: 1_240_000 } : null },
    { stepId: "gates", title: "Automatic checks on the outputs", kind: "gate", state: workDone ? "done" : "pending", stateLabel: workDone ? "Done" : "Not started", eventCount: workDone ? 2 : 0, tokens: null },
    { stepId: "check", title: "Independent check", kind: "check", state: status === "done" || status === "prior" ? "done" : status === "checking" ? "active" : "pending", stateLabel: status === "done" || status === "prior" ? "Done" : status === "checking" ? "Current step" : "Not started", eventCount: status === "done" ? 3 : 1, tokens: status === "done" ? { label: "125k", detail: "20k in · 100k cached · 5k out", total: 125_000 } : null },
  ];
}

function playbook(): PlaybookView {
  const base = { hasProject: true, cardId: null, cardTitle: "", workflow: null, steps: [], openStep: null };
  if (scenario() === "no-project") return { ...base, hasProject: false, kind: "nothing" };
  if (scenario() === "planner") return { ...base, kind: "planner", cardId: planner.cardId, cardTitle: planner.title };
  if (scenario() === "revising") return { ...base, kind: "planner", cardId: revising.cardId, cardTitle: revising.title };
  if (scenario() === "discarded") return { ...base, kind: "discarded-plan", cardId: planner.cardId, cardTitle: planner.title };
  const current = selected();
  if (!current) return { ...base, kind: "nothing" };
  if (current === prior.cardId) {
    return { ...base, kind: "task", cardId: current, cardTitle: prior.title, steps: stepsFor("prior"), openStep: openSteps[current] ?? null };
  }
  const majorIndex = majors.findIndex((major) => major.substeps.some((step) => step.card === current));
  const step = allSubsteps().find((candidate) => candidate.card === current);
  if (!step) return { ...base, kind: "nothing" };
  const titleOf = (id: string) => allSubsteps().find((candidate) => candidate.id === id)?.title ?? id;
  const waitingOn = step.deps.filter((dep) => allSubsteps().find((candidate) => candidate.id === dep)?.status !== "done");
  return {
    ...base,
    kind: "workflow-task",
    cardId: current,
    cardTitle: step.title,
    workflow: {
      title: workflowTitle,
      graph: graph(current),
      substep: {
        substepId: step.id,
        title: step.title,
        summary: step.summary ?? "",
        majorTitle: majors[majorIndex]?.title ?? "",
        majorIndex,
        status: step.status,
        statusLabel: step.label,
        after: step.deps.map(titleOf),
        waitingOn: waitingOn.map(titleOf),
        eta: etaOf(step),
        tokens: step.status === "done" ? { label: "1.4M", detail: "120k in · 1.2M cached · 45k out", total: 1_365_000 } : null,
      },
    },
    steps: stepsFor(step.status),
    openStep: openSteps[current] ?? null,
  };
}

/** Commands that would wait on the workspace: `slow` never answers, `error` fails. */
function answer<T>(build: () => T): T | Promise<T> {
  if (scenario() === "slow") return new Promise<T>(() => {});
  if (scenario() === "error") return Promise.reject("The project's cards could not be read: research/cards/r0010.md is not valid front matter.");
  return build();
}

/** What the fake app was asked to do with selections, for browser tests. */
const selectionActs: { ids: string[]; action: unknown }[] = [];
(window as unknown as { selectionActs: typeof selectionActs }).selectionActs = selectionActs;

function selectionOptions(ids: string[]) {
  const steps = allSubsteps().filter((step) => ids.includes(step.card));
  const where = (states: SubstepState[]) => steps.filter((step) => states.includes(step.status)).map((step) => step.card);
  return {
    canStart: where(["ready", "paused", "needs-you"]),
    canStop: where(["working", "queued"]),
    canCheck: [] as string[],
    titles: steps.map((step) => step.title),
  };
}

export const handlers: Record<string, Handler> = {
  selection_options: ({ cardIds }) => selectionOptions(cardIds as string[]),
  selection_act: ({ cardIds, action }) => {
    const ids = cardIds as string[];
    selectionActs.push({ ids, action });
    const options = selectionOptions(ids);
    const kind = (action as { kind: string }).kind;
    const n = kind === "start" ? options.canStart.length : kind === "stop" ? options.canStop.length : ids.length;
    const words: Record<string, string> = { start: "Started", stop: "Stopped", "run-on": "Moved", "check-again": "Started the check of" };
    return `${words[kind] ?? "Did"} ${n === 1 ? "1 substep" : `${n} substeps`}.`;
  },
  board: () => answer(board),
  playbook: () => answer(playbook),
  toggle_step: ({ stepId }) => {
    const current = selected();
    if (current) openSteps[current] = openSteps[current] === stepId ? null : (stepId as string);
    changed();
    return null;
  },
  move_graph_tile: ({ substepId, x, y }) => {
    positions[substepId as string] = { x: Math.max(TILE.padding, x as number), y: Math.max(TILE.padding, y as number) };
    return null;
  },
  reset_graph_layout: () => {
    for (const id of Object.keys(positions)) delete positions[id];
    return null;
  },
};
