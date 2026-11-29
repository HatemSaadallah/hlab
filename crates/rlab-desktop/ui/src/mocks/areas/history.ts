import type {
  DecisionEntry,
  DecisionFilter,
  DecisionLogView,
  Overview,
  ReviewView,
  RunCharts,
  RunsView,
  StepEventsView,
  TimelineFilter,
  TimelineView,
} from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";
import { r4Charts, runR3, runR4, runRunning } from "./history/runs";
import { timelineFor, workKeyLines } from "./history/timeline";
import { handlers as shell } from "./shell";

function selectedCard(): { id: string; title: string } | null {
  const overview = shell.overview!({}) as Overview;
  const id = overview.selectedCard;
  if (!id) return null;
  const card = overview.cards.find((c) => c.id === id);
  return { id, title: card?.title ?? id };
}

const reviewByCard: Record<string, ReviewView> = {
  "r0010-smoke-run-and-vram-time": {
    cardId: "r0010-smoke-run-and-vram-time",
    cardTitle: "Smoke run and VRAM/time budget",
    status: "check",
    gates: [
      { id: "G1", title: "Plan frozen before the run", meaning: "the plan is frozen before the run", status: "passed", failure: null },
      { id: "G2", title: "Run finished with its metrics", meaning: "the run succeeded and wrote its metrics", status: "passed", failure: null },
      { id: "G3", title: "Results recompute", meaning: "frozen files are unchanged and the claims recompute", status: "passed", failure: null },
      { id: "G4", title: "Independent check", meaning: "the independent check approved the work", status: "failed", failure: "Failed at check #1" },
    ],
    checking: false,
    canStart: true,
    lastError: null,
    verdictError: null,
    verdict: {
      number: 1,
      passed: false,
      title: "Independent check #1 failed — 3 findings",
      blockers: 1,
      majors: 1,
      minors: 1,
      reviewed: ["src/lpl/probe_eval.py", "src/lpl/train_lpl.py", "configs/smoke_bf16.yaml"],
      checkers: [
        {
          checker: "Codex",
          passed: false,
          summary: "The 3-epoch smoke run stayed well inside the 8 GiB VRAM budget, but the linear probe fits and evaluates on the same validation split.",
          findings: [
            {
              severity: "blocker",
              file: "src/lpl/probe_eval.py",
              line: 118,
              message: "Linear probe weights are fitted on val_loader and evaluated on the same val_loader, inflating val/probe_acc.",
              fix: "Fit the linear probe on the frozen training split and report accuracy on the held-out validation split only.",
            },
            {
              severity: "major",
              file: "src/lpl/train_lpl.py",
              line: 204,
              message: "Layer 8 dead-unit fraction remains at 26.6% after warmup; full training may collapse deeper representations.",
              fix: "Log per-layer gradient norms during warmup and verify the decorrelation weight on l7–l8.",
            },
            {
              severity: "minor",
              file: "configs/smoke_bf16.yaml",
              line: 19,
              message: "Seed is hardcoded to 0 without noting the multi-seed plan for the full reproduction.",
              fix: null,
            },
          ],
        },
      ],
    },
  },
  "r0013-ablate-decorrelation": {
    cardId: "r0013-ablate-decorrelation",
    cardTitle: "Ablate the decorrelation term",
    status: "check",
    gates: [
      { id: "G1", title: "Plan frozen before the run", meaning: "the plan is frozen before the run", status: "passed", failure: null },
      { id: "G2", title: "Run finished with its metrics", meaning: "the run succeeded and wrote its metrics", status: "passed", failure: null },
      { id: "G3", title: "Results recompute", meaning: "frozen files are unchanged and the claims recompute", status: "passed", failure: null },
      { id: "G4", title: "Independent check", meaning: "the independent check approved the work", status: "pending", failure: null },
    ],
    checking: false,
    canStart: true,
    lastError: "Codex timed out after 180 s while reading runs/r1/metrics.jsonl",
    verdictError: null,
    verdict: null,
  },
  "r0009-lpl-convnet-implementation": {
    cardId: "r0009-lpl-convnet-implementation",
    cardTitle: "LPL ConvNet implementation",
    status: "done",
    gates: [
      { id: "G1", title: "Plan frozen before the run", meaning: "the plan is frozen before the run", status: "passed", failure: null },
      { id: "G2", title: "Run finished with its metrics", meaning: "the run succeeded and wrote its metrics", status: "passed", failure: null },
      { id: "G3", title: "Results recompute", meaning: "frozen files are unchanged and the claims recompute", status: "skipped", failure: null },
      { id: "G4", title: "Independent check", meaning: "the independent check approved the work", status: "passed", failure: null },
    ],
    checking: false,
    canStart: false,
    lastError: null,
    verdictError: null,
    verdict: {
      number: 2,
      passed: true,
      title: "Independent check #2 passed",
      blockers: 0,
      majors: 0,
      minors: 0,
      reviewed: ["src/lpl/convnet.py", "tests/test_lpl_convnet.py"],
      checkers: [
        {
          checker: "Codex",
          passed: true,
          summary: "All 8 local plasticity layers match the paper's pooling and receptive-field schedule, and unit tests cover gradient isolation.",
          findings: [],
        },
      ],
    },
  },
};

type RawDecision = DecisionEntry & { day: string; kind: "decision" | "choice" | "check" };

/** "2026-11-29" in local time, as the decision log writes days (not UTC's). */
function localDay(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

const todayKey = localDay(new Date());
const yesterdayDate = new Date();
yesterdayDate.setDate(yesterdayDate.getDate() - 1);
const yesterdayKey = localDay(yesterdayDate);

const allDecisions: RawDecision[] = [
  {
    id: "d5",
    day: todayKey,
    time: "21:40",
    author: "rlab",
    task: "r0010-smoke-run-and-vram-time",
    taskTitle: "Smoke run and VRAM/time budget",
    what: "Independent check #1 failed with 1 blocker in `probe_eval.py`",
    why: "the linear probe fitted and scored on the same validation split.",
    kind: "check",
  },
  {
    id: "d4",
    day: todayKey,
    time: "21:12",
    author: "you",
    task: "r0010-smoke-run-and-vram-time",
    taskTitle: "Smoke run and VRAM/time budget",
    what: "Approved batch size `128` with `bf16` mixed precision for smoke runs",
    why: "batch size 256 hit 7.94 GiB on the 8 GiB RTX 4060 and OOMed at epoch 1.",
    kind: "choice",
  },
  {
    id: "d3",
    day: todayKey,
    time: "20:05",
    author: "agent",
    task: "r0010-smoke-run-and-vram-time",
    taskTitle: "Smoke run and VRAM/time budget",
    what: "Switched smoke target from `local` to `hpc-sam` after OOM in run `r3`",
    why: "Sam's HPC keeps epoch time around 11 s with headroom for layer probes.",
    kind: "decision",
  },
  {
    id: "d2",
    day: yesterdayKey,
    time: "18:30",
    author: "lead",
    task: "r0009-lpl-convnet-implementation",
    taskTitle: "LPL ConvNet implementation",
    what: "Marked `r0009` done after independent check #2 passed",
    why: "all local-rule isolation tests passed without cross-layer gradient leakage.",
    kind: "check",
  },
  {
    id: "d1",
    day: yesterdayKey,
    time: "14:15",
    author: "you",
    task: null,
    taskTitle: null,
    what: "Approved the 6-card workflow for STL-10 LPL ConvNet reproduction",
    why: "the smoke run verifies VRAM and wall-clock budget before launching the 800-epoch job.",
    kind: "choice",
  },
];

function keepsDecision(entry: RawDecision, filter: DecisionFilter): boolean {
  if (filter === "everything") return true;
  if (filter === "decisions") return entry.kind === "decision" || entry.kind === "choice";
  if (filter === "your-choices") return entry.author === "you";
  return entry.kind === "check";
}

function decisionLogFor(filter: DecisionFilter, query: string): DecisionLogView {
  const q = query.trim().toLowerCase();
  const searched = allDecisions.filter((e) => {
    if (!q) return true;
    return [e.what, e.why ?? "", e.task ?? "", e.taskTitle ?? ""].some((s) => s.toLowerCase().includes(q));
  });
  const filterMeta: { filter: DecisionFilter; label: string }[] = [
    { filter: "everything", label: "Everything" },
    { filter: "decisions", label: "Decisions" },
    { filter: "your-choices", label: "Your choices" },
    { filter: "checks", label: "Checks" },
  ];
  const filters = filterMeta.map((m) => ({
    ...m,
    count: searched.filter((e) => keepsDecision(e, m.filter)).length,
  }));
  const kept = searched.filter((e) => keepsDecision(e, filter));
  const days: DecisionLogView["days"] = [];
  for (const entry of kept) {
    const row: DecisionEntry = {
      id: entry.id,
      time: entry.time,
      author: entry.author,
      task: entry.task,
      taskTitle: entry.taskTitle,
      what: entry.what,
      why: entry.why,
    };
    const last = days[days.length - 1];
    if (last && last.day === entry.day) last.entries.push(row);
    else days.push({ id: `day-${days.length}`, day: entry.day, entries: [row] });
  }
  return {
    path: "research/decision-log.md",
    exists: true,
    filter,
    filters,
    days,
    shown: kept.length,
    total: allDecisions.length,
  };
}

/** Files the fake app was asked to open, for browser tests: [path, how]. */
const opened: [string, string][] = [];
(window as unknown as { openedFiles: typeof opened }).openedFiles = opened;
let preferredOpener: string = "vs-code";

export const handlers: Record<string, Handler> = {
  file_openers: () => ({ available: ["vs-code", "cursor", "default-app", "folder"], preferred: preferredOpener }),
  open_file: ({ path, how }) => {
    opened.push([path as string, how as string]);
    if (how !== "folder") preferredOpener = how as string;
    return null;
  },
  timeline: ({ filter }) => {
    const card = selectedCard();
    const active = (filter as TimelineFilter | undefined) ?? "key";
    if (!card) return { cardId: null, cardTitle: "", filter: active, filters: [], sections: [], events: 0 } satisfies TimelineView;
    return timelineFor(card.id, card.title, active);
  },
  step_events: (): StepEventsView => ({
    lines: workKeyLines.slice(0, 6),
    more: 4,
    hidden: 9,
    emptyNote: "Only file reads and tool use so far.",
  }),
  card_runs: (): RunsView => {
    const card = selectedCard();
    if (!card) return { cardId: null, cardTitle: "", runs: [], targetsError: null };
    if (card.id === "r0011-full-convnet-reproduction") {
      return { cardId: card.id, cardTitle: card.title, runs: [], targetsError: null };
    }
    if (card.id === "r0013-ablate-decorrelation") {
      return { cardId: card.id, cardTitle: card.title, runs: [runRunning], targetsError: null };
    }
    // `?runs=revised`: r3 was started before a change to the workflow redid its substep.
    const revised = new URLSearchParams(location.search).get("runs") === "revised";
    const older = revised ? { ...runR3, workflowRevision: 1, superseded: "From revision 1: this substep was redone in revision 2, so these results no longer count." } : runR3;
    return { cardId: card.id, cardTitle: card.title, runs: [runR4, older], targetsError: null };
  },
  run_charts: ({ run }): RunCharts => ({
    run: String(run ?? "r4"),
    charts: run === "r4" ? r4Charts : [],
  }),
  open_run_folder: () => null,
  accept_run_files: ({ run, reason }) => {
    if (!(reason as string).trim()) throw "Say why these files can be trusted.";
    for (const card of [runR4, runR3, runRunning]) if (card.run === run) card.changedFiles = [];
    changed();
    return null;
  },
  card_review: (): ReviewView => {
    const card = selectedCard();
    if (!card) {
      return {
        cardId: null,
        cardTitle: "",
        status: null,
        gates: [],
        checking: false,
        canStart: false,
        lastError: null,
        verdict: null,
        verdictError: null,
      };
    }
    return (
      reviewByCard[card.id] ?? {
        cardId: card.id,
        cardTitle: card.title,
        status: "plan",
        gates: [{ id: "G1", title: "Plan frozen before the run", meaning: "the plan is frozen before the run", status: "pending", failure: null }],
        checking: false,
        canStart: false,
        lastError: null,
        verdict: null,
        verdictError: null,
      }
    );
  },
  start_review_check: ({ cardId }) => {
    const view = reviewByCard[String(cardId ?? "")];
    if (view) {
      view.checking = true;
      view.canStart = false;
      view.lastError = null;
      changed();
    }
    return null;
  },
  decision_log: ({ filter, query }) =>
    decisionLogFor((filter as DecisionFilter | undefined) ?? "everything", String(query ?? "")),
  open_decision_log: () => null,
};
