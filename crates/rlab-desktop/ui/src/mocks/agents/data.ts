// Fake conversations and substep states for the agents area, one per mock card, so every
// status card can be looked at in the browser.
import type { ChatEntry, ChatPanel, StatusCard, StatusKind, SubstepFeed } from "$lib/ipc/bindings";

export const LEAD = "lead";
export const now = () => Date.now() / 1000;

const busyKinds: StatusKind[] = ["working", "queued", "being-checked", "waiting-for-runs", "waiting-for-plan-review"];

export function status(kind: StatusKind, headline: string, hint: string, extra: Partial<StatusCard> = {}): StatusCard {
  return { kind, headline, hint, since: null, until: null, busy: busyKinds.includes(kind), ...extra };
}

export const backends = [
  { backend: "claude" as const, label: "Claude" },
  { backend: "codex" as const, label: "Codex" },
  { backend: "agy" as const, label: "AGY" },
];

const working: ChatEntry[] = [
  { kind: "notice", text: "Resumed this card's Claude session.", error: false },
  { kind: "user", text: "Keep the batch at 64 and log peak VRAM every 50 steps." },
  { kind: "agent", text: "Understood. I'll run a **200-step smoke run** first and record `torch.cuda.max_memory_allocated()`." },
  { kind: "tool", description: "Reading train.py", detail: "src/train.py", input: null, output: null, state: "done", nested: false },
  { kind: "tool", description: "Editing config.yaml", detail: "configs/smoke.yaml", input: null, output: null, state: "done", nested: false },
  {
    kind: "tool",
    description: "Running a command",
    detail: "uv run python -m train --config configs/smoke.yaml --steps 200",
    input: "uv run python -m train --config configs/smoke.yaml --steps 200",
    output: "step 200/200  loss=0.412  peak_vram=6.1GiB  0.42s/step",
    state: "done",
    nested: false,
  },
  { kind: "tool", description: "Updating its time estimate", detail: "25 min left: smoke run, then the budget table", input: null, output: null, state: "done", nested: false },
  {
    kind: "agent",
    text: "The smoke run finished cleanly.\n\n| steps | peak VRAM | time/step |\n|---|---|---|\n| 200 | 6.1 GiB | 0.42 s |\n\nNext I'll extrapolate the full run's budget.",
  },
  { kind: "tool", description: "Running a command", detail: "uv run python scripts/budget.py --steps 60000", input: null, output: null, state: "running", nested: false },
];

// The feed's empty-state text, as substep_feed words it.
export const STARTING_HINT = "What its agent reads, runs and says shows up here. Send it a note below to start it with your instructions.";
export const SETTLED_HINT = "No conversation was recorded. You can still ask its agent about the work below.";

function feed(cardId: string, title: string, overrides: Partial<SubstepFeed>): SubstepFeed {
  return {
    cardId,
    title,
    runsOn: { current: "claude", options: backends, pending: null },
    status: status("not-started", "Not started", "Its agent has not started yet. Start it, or it starts on its own once the substeps before it pass."),
    canContinue: false,
    canInterrupt: false,
    toggle: "start",
    canReopen: false,
    limit: null,
    check: null,
    hasSession: false,
    entries: [],
    earlier: 0,
    historyError: null,
    emptyHint: STARTING_HINT,
    waitingFirstPrompt: null,
    pending: null,
    morePending: 0,
    composerHint: null,
    ...overrides,
  };
}

export function initialFeeds(): Record<string, SubstepFeed> {
  return {
    "r0010-smoke-run-and-vram-time": feed("r0010-smoke-run-and-vram-time", "Smoke run and VRAM/time budget", {
      status: status("working", "Running a command", "Its agent is working. You can add context or interrupt it.", { since: now() - 185 }),
      canInterrupt: true,
      toggle: "stop",
      hasSession: true,
      entries: working,
      earlier: 12,
    }),
    "r0011-full-convnet-reproduction": feed("r0011-full-convnet-reproduction", "Full ConvNet reproduction", {
      status: status("paused", "Paused", "Its agent worked on this before and is not running now. Start it to continue the same conversation."),
      runsOn: { current: "codex", options: backends, pending: null },
    }),
    "r0009-lpl-convnet-implementation": feed("r0009-lpl-convnet-implementation", "LPL ConvNet implementation", {
      status: status("done", "Done · passed its check", "Its work passed the independent check. Reopen it to change the work; it will be checked again."),
      toggle: null,
      canReopen: true,
      hasSession: true,
      emptyHint: SETTLED_HINT,
      composerHint: "It answers without changing its files. To change the work, reopen it.",
      entries: [
        { kind: "tool", description: "Completing the step", detail: "step work", input: null, output: null, state: "done", nested: false },
        { kind: "agent", text: "Implemented the LPL layer with the Hebbian and predictive terms; unit tests pass (`pytest -q`, 14 passed)." },
        { kind: "notice", text: "Independent check #1 passed: no findings.", error: false },
      ],
    }),
    "r0008-data-pipeline": feed("r0008-data-pipeline", "STL-10 data pipeline and augmentations", {
      status: status("done-unchecked", "Done without its check", "Marked done without its independent check. Reopen it to change the work."),
      toggle: null,
      canReopen: true,
      emptyHint: SETTLED_HINT,
      composerHint: "It answers without changing its files. To change the work, reopen it.",
    }),
    "r0012-layer-probe-analysis": feed("r0012-layer-probe-analysis", "Layer-wise linear probe analysis", {
      status: status("stopped-early", "Stopped before finishing its step", "It ended its turn without finishing, even after Assay asked it to carry on. Read its last message and tell it what to do."),
      canContinue: true,
      toggle: "stop",
      hasSession: true,
      entries: [
        { kind: "agent", text: "I trained probes on layers 1–4. Layer 3 reaches 71.2% but I'm unsure whether to freeze the encoder." },
        { kind: "notice", text: "Its turn ended before the substep was finished; Assay asked it to carry on.", error: false },
        { kind: "notice", text: "Its turn ended before the substep was finished; Assay asked it to carry on.", error: false },
      ],
    }),
    "r0013-ablate-decorrelation": feed("r0013-ablate-decorrelation", "Ablate the decorrelation term", {
      status: status("waiting-for-check", "Waiting for its check", "Its work is done; the independent check has not run yet."),
      toggle: null,
      check: { error: "Codex reached its usage limit; it resets at 18:40.", running: false },
      emptyHint: SETTLED_HINT,
      composerHint: "It answers without changing its files while it is being checked.",
    }),
  };
}

export function unknownFeed(cardId: string): SubstepFeed {
  return feed(cardId, cardId, {});
}

export function initialPanel(): ChatPanel {
  return {
    target: LEAD,
    planning: false,
    title: "Project chat",
    subtitle: "The lead answers questions about all the work and acts on it for you.",
    status: status("idle", "Waiting for your message", "The lead finished its turn and waits for you."),
    usage: { fiveHour: 0.62, sevenDay: 0.31, resetsAt: now() + 2 * 3600 + 14 * 60 },
    models: ["Default", "Fable", "Opus", "Sonnet", "Haiku"].map((label) => ({ id: label.toLowerCase(), label, selected: label === "Opus" })),
    efforts: [
      ["default", "Default"],
      ["low", "Low"],
      ["medium", "Medium"],
      ["high", "High"],
      ["xhigh", "Extra high"],
      ["max", "Max"],
    ].map(([id, label]) => ({ id: id as "default", label: label ?? "", selected: id === "high" })),
    limit: null,
    entries: [
      { kind: "notice", text: "Resumed this card's Claude session.", error: false },
      { kind: "user", text: "Where are we on the ConvNet reproduction? Anything blocking?" },
      { kind: "tool", description: "Checking the workflow's progress", detail: "", input: null, output: null, state: "done", nested: false },
      { kind: "tool", description: "Reading a substep's details", detail: "r0013-ablate-decorrelation", input: null, output: null, state: "done", nested: false },
      {
        kind: "agent",
        text: "Two of six substeps are done.\n\n- **Smoke run** is measuring the VRAM budget now (about 25 min left).\n- **Ablate the decorrelation term** waits for its independent check: Codex hit its usage limit, so the check could not run. You can retry after 18:40 or skip it from that substep.\n\nNothing else is blocked. See the [STL-10 paper](https://cs.stanford.edu/~acoates/stl10/) for the split I used.",
      },
    ],
    historyError: null,
    pending: null,
    morePending: 0,
    composer: { sendLabel: "Send", running: true, canInterrupt: false },
  };
}
