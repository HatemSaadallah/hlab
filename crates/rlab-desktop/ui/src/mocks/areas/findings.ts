// The Findings tab's fake data: three hypotheses from the plan's table, two experiments
// testing them, a plan review that failed, and claims in every state.
import type { ClaimView, ExperimentView, FindingsView, HypothesisView } from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";

const today = (hour: number, minute: number) => {
  const at = new Date();
  at.setHours(hour, minute, 0, 0);
  return at.getTime();
};

function claim(over: Partial<ClaimView> & Pick<ClaimView, "cardId" | "id">): ClaimView {
  return {
    measure: "probe_acc · last",
    value: "0.612",
    tolerance: "0.005",
    run: "r4",
    tests: "C4",
    holds: true,
    problem: null,
    files: "unchanged",
    second: null,
    signed: null,
    macroText: `\\assayclaim{${over.cardId}}{${over.id}}`,
    ...over,
  };
}

const ablations = "r0013-conv-net-ablations";
const baselines = "r0014-conv-net-baselines";

const state = {
  signed: { [`${ablations}/decorr_drop`]: today(20, 14) } as Record<string, number>,
  analysing: false,
};

function ablationClaims(): ClaimView[] {
  return [
    claim({
      cardId: ablations,
      id: "decorr_drop",
      measure: "probe_acc drop · mean of 3 seeds",
      value: "2.8",
      tolerance: "0.1",
      run: "r10",
      second: { value: "2.7", agrees: true, runs: ["r10"], how: "Mean over seeds 0–2 of r10, last epoch." },
    }),
    claim({
      cardId: ablations,
      id: "top_layer_acc",
      measure: "probe_acc, block 8 · last",
      value: "0.612",
      run: "r4",
      second: { value: "0.580", agrees: false, runs: ["r4", "r5", "r6"], how: "Mean of all three seeds' last epoch; r4 alone is one seed." },
    }),
    claim({
      cardId: ablations,
      id: "pr_block8",
      measure: "participation_ratio, block 8 · last",
      value: "2.41",
      tolerance: "0.01",
      run: "r10",
      tests: null,
    }),
  ].map((found) => {
    const at = state.signed[`${found.cardId}/${found.id}`];
    return at ? { ...found, signed: { signedMs: at, note: "Checked the per-seed curves." } } : found;
  });
}

function experiments(): ExperimentView[] {
  return [
    {
      cardId: ablations,
      title: "Conv net ablations",
      status: "In progress",
      plan: { number: 2, outcome: "passed", findings: [], current: true, path: `.rlab/checks/${ablations}/plan/002.md` },
      planRequired: true,
      tried: { configs: 3, runs: 9, failed: 2, text: "3 configurations, 9 runs (2 failed)" },
      check: { number: 2, passed: true, detail: "codex · 1 minor note" },
      second: state.analysing
        ? null
        : { number: 1, analyst: "claude (Claude)", agreeing: 1, claims: 2, conclusion: "The decorrelation term matters; the top-layer number depends on which seeds are counted." },
      secondRunning: state.analysing,
      secondError: null,
      tests: ["C4"],
      claims: ablationClaims(),
      problem: null,
    },
    {
      cardId: baselines,
      title: "Conv net baselines",
      status: "Blocked",
      plan: {
        number: 1,
        outcome: "failed",
        findings: [
          "Major · config.yaml: one seed only, so no spread can be reported",
          "Major · run.sh: a checkpoint every epoch would fill the 46 GiB quota",
        ],
        current: true,
        path: `.rlab/checks/${baselines}/plan/001.md`,
      },
      planRequired: true,
      tried: { configs: 1, runs: 1, failed: 0, text: "1 configuration, 1 run" },
      check: null,
      second: null,
      secondRunning: false,
      secondError: null,
      tests: ["C7"],
      claims: [],
      problem: null,
    },
  ];
}

function hypotheses(): HypothesisView[] {
  const base = { note: null, source: "research/experiments/reproduction-plan.md", secondVerdicts: [] };
  return [
    {
      ...base,
      id: "C4",
      statement: "Decorr. off → dimensional (not activity) collapse",
      supportedIf: "block-8 PR ≤ 3, block-8 mean activity ≥ 10 % of LPL's, block-8 accuracy ≤ LPL − 15 pp",
      falsifiedIf: "any fails",
      standing: "supported",
      verdicts: [{ cardId: ablations, verdict: "supported", why: "" }],
      secondVerdicts: [{ cardId: ablations, verdict: "supported", why: "PR 2.4 and the accuracy drop meet every bound." }],
      cards: [ablations],
    },
    {
      ...base,
      id: "C6",
      statement: "Temporal contiguity is needed: LPL shuffled is worse than LPL",
      supportedIf: "shuffled block-8 accuracy ≤ LPL − 10 pp",
      falsifiedIf: "margin fails",
      standing: "not-tested",
      verdicts: [],
      cards: [],
    },
    {
      ...base,
      id: "C7",
      note: "(sanity)",
      statement: "Supervised layer-local is the ceiling",
      supportedIf: "supervised block-8 accuracy > LPL's",
      falsifiedIf: "supervised ≤ LPL (would point to a bug in the baseline)",
      standing: "in-progress",
      verdicts: [],
      cards: [baselines],
    },
  ];
}

function view(): FindingsView {
  const found = experiments();
  const claims = found.flatMap((experiment) => experiment.claims);
  const compared = claims.filter((c) => c.second);
  return {
    hasProject: true,
    summary: {
      hypotheses: 3,
      supported: 1,
      refuted: 0,
      open: 2,
      claims: claims.length,
      holding: claims.filter((c) => c.holds).length,
      signed: claims.filter((c) => c.signed).length,
      compared: compared.length,
      agreeing: compared.filter((c) => c.second?.agrees).length,
      plansPassed: 1,
      plansFailed: 1,
    },
    hypotheses: hypotheses(),
    experiments: found,
    sources: ["research/experiments/reproduction-plan.md"],
  };
}

export const handlers: Record<string, Handler> = {
  findings: () => view(),
  findings_sign: ({ cardId, claim }) => {
    state.signed[`${String(cardId)}/${String(claim)}`] = Date.now();
    changed();
    return null;
  },
  findings_withdraw: ({ cardId, claim }) => {
    delete state.signed[`${String(cardId)}/${String(claim)}`];
    changed();
    return null;
  },
  findings_second_opinion: () => {
    state.analysing = true;
    changed();
    setTimeout(() => {
      state.analysing = false;
      changed();
    }, 1500);
    return null;
  },
  findings_export_claims: () => "Wrote 3 claims to research/claims.tex and research/claims.json. 2 are not signed off yet and print marked.",
  findings_package: () => "Wrote artifacts/lpl-study-study.tar.gz: 412 files, 9 runs, 3 claims (1 of 3 hold and are signed off).",
};
