import type { CardRow, Overview } from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";

const cards: CardRow[] = [
  { id: "r0010-smoke-run-and-vram-time", title: "Smoke run and VRAM/time budget", kind: "experiment", status: "plan", step: "check", progress: { done: 1, total: 2, current: "active" }, parent: "r0001-workflow" },
  { id: "r0011-full-convnet-reproduction", title: "Full ConvNet reproduction", kind: "reproduce", status: "plan", step: "work", progress: { done: 0, total: 2, current: "pending" }, parent: "r0001-workflow" },
  { id: "r0009-lpl-convnet-implementation", title: "LPL ConvNet implementation", kind: "feature", status: "done", step: "check", progress: { done: 2, total: 2, current: "done" }, parent: "r0001-workflow" },
  { id: "r0008-data-pipeline", title: "STL-10 data pipeline and augmentations", kind: "data", status: "done", step: "check", progress: { done: 2, total: 2, current: "done" }, parent: "r0001-workflow" },
  { id: "r0012-layer-probe-analysis", title: "Layer-wise linear probe analysis", kind: "eval", status: "needs-you", step: "work", progress: { done: 0, total: 2, current: "needs-you" }, parent: "r0001-workflow" },
  { id: "r0013-ablate-decorrelation", title: "Ablate the decorrelation term", kind: "experiment", status: "check", step: "check", progress: { done: 1, total: 2, current: "active" }, parent: "r0001-workflow" },
];

const overview: Overview = {
  root: "/data/neuroscience-project",
  name: "neuroscience-project",
  hasProject: true,
  error: null,
  cards,
  selectedCard: "r0010-smoke-run-and-vram-time",
};

export const handlers: Record<string, Handler> = {
  overview: () => overview,
  select_card: ({ cardId }) => {
    overview.selectedCard = cardId as string;
    changed();
    return null;
  },
  open_project: () => null,
  dismiss_error: () => {
    overview.error = null;
    changed();
    return null;
  },
};
