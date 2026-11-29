// A realistic proposed change to the running LPL workflow: rewrite the finished code as
// notebooks. Two substeps are redone, the runs built on them go out of date, the probe
// analysis is replaced by a notebook, and AGENTS.md gets a rule.
import type { ProposedPlan, ProposedRevision, RevisedSubstep } from "$lib/ipc/bindings";
import { proposedPlan } from "./plan";

function changedPlan(): ProposedPlan {
  const plan = proposedPlan();
  const analysis = plan.majorSteps[2]!;
  analysis.substeps = [
    {
      id: "probe-notebook",
      title: "Probe analysis notebook",
      summary: "Linear probes per layer in notebooks/04_probes.ipynb, with the Table 2 comparison.",
      kind: "Work",
      starts: "After Full ConvNet reproduction",
      dependsOn: ["full"],
      produces: ["notebooks/04_probes.ipynb", "results/probes.csv"],
      asks: [],
      gate: "Gate G3: Lint",
      estimate: "about 1 h 20 min",
    },
  ];
  const probe = plan.graph.nodes.find((node) => node.substepId === "probe")!;
  probe.substepId = "probe-notebook";
  probe.title = "Probe analysis notebook";
  return { ...plan, revision: "rev-r2-1" };
}

function substep(id: string, title: string, extra: Partial<RevisedSubstep>): RevisedSubstep {
  return { id, title, change: "unchanged", changeLabel: "Unchanged", reason: "", rewired: null, now: null, replacedBy: [], ...extra };
}

export function proposedRevision(): ProposedRevision {
  const hour = 3600;
  const now = Date.now() / 1000;
  return {
    summary:
      "Rewrite every finished code substep as Jupyter notebooks, as you asked on 28 November. The data pipeline and the model are redone as notebooks; the runs that used them rerun once they pass, and the probe analysis becomes a notebook of its own. Cached data and checkpoints are kept.",
    draft: "rev-r2-1",
    fromRevision: 1,
    toRevision: 2,
    plan: changedPlan(),
    majorSteps: [
      {
        id: "setup",
        title: "Data and model",
        substeps: [
          substep("data", "STL-10 data pipeline and augmentations", { change: "redo", changeLabel: "Redo", now: "Done", reason: "Move the pipeline into notebooks/01_data.ipynb. Keep the cached splits in data/stl10/; only the code moves." }),
          substep("model", "LPL ConvNet implementation", { change: "redo", changeLabel: "Redo", now: "Done", reason: "Rewrite src/lpl.py as notebooks/02_lpl_model.ipynb and keep src/lpl.py as a thin import for the cluster runs." }),
        ],
      },
      {
        id: "runs",
        title: "Training runs",
        substeps: [
          substep("smoke", "Smoke run and VRAM/time budget", { change: "out-of-date", changeLabel: "Out of date", now: "Done", reason: "Built on “STL-10 data pipeline and augmentations”, “LPL ConvNet implementation”, which change; it reruns after they have passed" }),
          substep("budget", "Choose the training budget", {
            now: "Done",
            // Kept, but no longer waiting for redone work: the review must say so.
            rewired: { text: "No longer waits for “LPL ConvNet implementation” (which this change redoes or takes out); now builds on “Read the paper and supplement”.", warning: true },
          }),
          substep("full", "Full ConvNet reproduction", { change: "out-of-date", changeLabel: "Out of date", now: "Working", reason: "Built on “Smoke run and VRAM/time budget”, which changes; it reruns after that has passed" }),
        ],
      },
      {
        id: "analysis",
        title: "Analysis",
        substeps: [substep("probe-notebook", "Probe analysis notebook", { change: "new", changeLabel: "New", reason: "Replaces “Layer-wise linear probe analysis”" })],
      },
      {
        id: "taken-out",
        title: "Taken out of the workflow",
        substeps: [
          substep("probe", "Layer-wise linear probe analysis", { change: "replaced", changeLabel: "Replaced", now: "Waiting on prerequisites", reason: "The probes move into a notebook with the comparison to Table 2.", replacedBy: ["Probe analysis notebook"] }),
        ],
      },
    ],
    counts: { unchanged: 1, redo: 2, replaced: 1, new: 1, removed: 0, outOfDate: 2 },
    rules: [
      {
        file: "AGENTS.md",
        change: "Analysis and data code lives in notebooks",
        text: "- Write data and analysis code as Jupyter notebooks under `notebooks/`, one per substep, that run top to bottom with `uv run jupyter nbconvert --execute`.",
      },
    ],
    obsoleteAgents: [{ cardId: "r0011-full-convnet-reproduction", title: "Full ConvNet reproduction", changeLabel: "Out of date" }],
    obsoleteRuns: [{ cardId: "r0011-full-convnet-reproduction", run: "r2", title: "Full ConvNet reproduction", target: "hpc-nour", started: now - 3 * hour, changeLabel: "Out of date" }],
    estimate: {
      now: "about 9 h 40 min",
      after: "about 13 h 5 min",
      delta: "Adds about 3 h 25 min",
      unknown: 0,
      cluster: "Rerunning costs about 18.5 slice-hours on the cluster, judging by 2 earlier runs of the work that reruns",
    },
    held: 1,
    problem: null,
  };
}
