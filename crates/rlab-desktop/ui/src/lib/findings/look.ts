// How findings read on screen: labels and tones for verdicts and states, and which
// hypotheses open by themselves.
import type { ClaimView, ExperimentView, HypothesisView, Standing, VerdictKind } from "$lib/ipc/bindings";
import type { Tone } from "$lib/ui/tone";

export const standingLook: Record<Standing, { label: string; tone: Tone }> = {
  supported: { label: "Supported", tone: "success" },
  refuted: { label: "Refuted", tone: "info" },
  inconclusive: { label: "Inconclusive", tone: "warning" },
  mixed: { label: "Verdicts differ", tone: "warning" },
  "in-progress": { label: "Being tested", tone: "accent" },
  "not-tested": { label: "Not tested yet", tone: "neutral" },
};

export const verdictLabel: Record<VerdictKind, string> = {
  supported: "supported",
  refuted: "refuted",
  inconclusive: "inconclusive",
};

/** The claims of `experiment` that are evidence for `hypothesis`. */
export function evidenceFor(experiment: ExperimentView, hypothesis: string): ClaimView[] {
  return experiment.claims.filter((claim) => claim.tests === hypothesis);
}

/** Claims that name no hypothesis the project defines, shown under their experiment. */
export function unlinkedClaims(experiment: ExperimentView, known: string[]): ClaimView[] {
  return experiment.claims.filter((claim) => !claim.tests || !known.includes(claim.tests));
}

/** Something about these claims or experiments waits on the researcher or went wrong. */
export function needsLook(experiments: ExperimentView[], claims: ClaimView[]): boolean {
  const planHeld = experiments.some((experiment) => experiment.plan?.outcome === "failed" && experiment.plan.current);
  const analysing = experiments.some((experiment) => experiment.secondRunning || experiment.secondError);
  const unsigned = claims.some((claim) => claim.holds && !claim.signed);
  const disagree = claims.some((claim) => claim.second && !claim.second.agrees);
  const broken = claims.some((claim) => !claim.holds);
  return planHeld || analysing || unsigned || disagree || broken;
}

/** Hypotheses open at first: those that need a look. */
export function openAtFirst(hypotheses: HypothesisView[], experiments: ExperimentView[]): string[] {
  return hypotheses
    .filter((hypothesis) => {
      const testing = experiments.filter((experiment) => hypothesis.cards.includes(experiment.cardId));
      const claims = testing.flatMap((experiment) => evidenceFor(experiment, hypothesis.id));
      return needsLook(testing, claims);
    })
    .map((hypothesis) => hypothesis.id);
}

/** "20:14" today, "28 Nov 20:14" otherwise. */
export function signedAt(ms: number, now = new Date()): string {
  const at = new Date(ms);
  const time = at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  if (at.toDateString() === now.toDateString()) return time;
  return `${at.getDate()} ${at.toLocaleString("en-GB", { month: "short" })} ${time}`;
}
