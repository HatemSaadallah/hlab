// A realistic proposed workflow for the fake plan review.
import type { PlannedSubstep, ProposedPlan } from "$lib/ipc/bindings";

function substep(id: string, title: string, extra: Partial<PlannedSubstep> = {}): PlannedSubstep {
  return { id, title, summary: "", kind: "Work", starts: "Starts right away, alongside other ready substeps", dependsOn: [], produces: [], asks: [], gate: null, estimate: null, ...extra };
}

export function proposedPlan(): ProposedPlan {
  return {
    title: "Reproduce LPL on STL-10",
    summary:
      "Rebuild the layer-wise predictive learning ConvNet, train it on STL-10 with the paper's schedule, and compare linear-probe accuracy per layer with Table 2. Differences from the paper are written down as they come up.",
    revision: "rev-3",
    substepCount: 6,
    readyCount: 2,
    majorSteps: [
      {
        id: "setup",
        title: "Data and model",
        summary: "Everything the runs need, checked on its own.",
        label: "Data and model (whole step)",
        substeps: [
          substep("data", "STL-10 data pipeline and augmentations", { summary: "Download, split and cache STL-10; match the paper's crops and flips.", produces: ["data/stl10/", "src/data.py"], estimate: "about 40 min" }),
          substep("model", "LPL ConvNet implementation", { summary: "The five-layer ConvNet with the predictive and decorrelation terms.", produces: ["src/lpl.py"], estimate: "about 1 h 30 min" }),
        ],
      },
      {
        id: "runs",
        title: "Training runs",
        summary: "",
        label: "Training runs (whole step)",
        substeps: [
          substep("smoke", "Smoke run and VRAM/time budget", { kind: "Run", starts: "After STL-10 data pipeline and augmentations, LPL ConvNet implementation", dependsOn: ["data", "model"], gate: "Gate G2: Run produced", estimate: "about 25 min" }),
          substep("budget", "Choose the training budget", { kind: "Asks you", starts: "After Smoke run and VRAM/time budget", dependsOn: ["smoke"], asks: ["Train for the paper's 800 epochs, or 200 to fit the GPU budget?"] }),
          substep("full", "Full ConvNet reproduction", { kind: "Run", starts: "After Choose the training budget", dependsOn: ["budget"], produces: ["results/lpl_full.json"], gate: "Gate G2: Run produced", estimate: "about 9 h" }),
        ],
      },
      {
        id: "analysis",
        title: "Analysis",
        summary: "Compare with the paper and explain any gap.",
        label: "Analysis (whole step)",
        substeps: [
          substep("probe", "Layer-wise linear probe analysis", { starts: "After Full ConvNet reproduction", dependsOn: ["full"], produces: ["results/probes.csv", "figures/probes.pdf"], gate: "Gate G3: Lint", estimate: "about 1 h" }),
        ],
      },
    ],
    graph: {
      columns: 5,
      rows: 2,
      nodes: [
        { substepId: "data", title: "STL-10 data pipeline and augmentations", major: 0, column: 0, row: 0 },
        { substepId: "model", title: "LPL ConvNet implementation", major: 0, column: 0, row: 1 },
        { substepId: "smoke", title: "Smoke run and VRAM/time budget", major: 1, column: 1, row: 0 },
        { substepId: "budget", title: "Choose the training budget", major: 1, column: 2, row: 0 },
        { substepId: "full", title: "Full ConvNet reproduction", major: 1, column: 3, row: 0 },
        { substepId: "probe", title: "Layer-wise linear probe analysis", major: 2, column: 4, row: 0 },
      ],
      edges: [
        { from: 0, to: 2 },
        { from: 1, to: 2 },
        { from: 2, to: 3 },
        { from: 3, to: 4 },
        { from: 4, to: 5 },
      ],
    },
  };
}
