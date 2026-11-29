import type { EventLine, TimelineFilter, TimelineSection, TimelineView } from "$lib/ipc/bindings";

const NOW = Math.floor(Date.now() / 1000);
export const minAgo = (m: number) => NOW - m * 60;

export const workKeyLines: EventLine[] = [
  {
    id: "e14",
    kind: "step",
    tone: "success",
    title: "Finished step work",
    detail: "Handed off to the independent check",
    detailMono: false,
    at: minAgo(18),
    from: null,
    items: [],
    file: null,
    facts: [
      { label: "Step", value: "work", mono: true, tone: null },
      { label: "Outcome", value: "Ready for independent check", mono: false, tone: "success" },
    ],
  },
  {
    id: "e13",
    kind: "run",
    tone: "success",
    title: "Full run r4 succeeded after 1 h 12 min",
    detail: "on Nour's HPC",
    detailMono: false,
    at: minAgo(22),
    from: null,
    items: [],
    file: null,
    facts: [
      { label: "Target", value: "Nour's HPC · hpc-nour", mono: false, tone: null },
      { label: "Slurm job", value: "797791", mono: true, tone: null },
      { label: "State", value: "Succeeded", mono: false, tone: null },
    ],
  },
  {
    id: "e11",
    kind: "commands",
    tone: "neutral",
    title: "Ran 4 commands",
    detail: null,
    detailMono: false,
    at: minAgo(29),
    from: minAgo(34),
    items: [
      { text: "uv run pytest tests/test_lpl_convnet.py -q", at: minAgo(34), hint: null, file: "/projects/lpl/uv run pytest tests/test_lpl_convnet.py -q" },
      { text: "uv run python -m lpl.smoke --epochs 3 --batch-size 128 --bf16", at: minAgo(32), hint: null, file: "/projects/lpl/uv run python -m lpl.smoke --epochs 3 --batch-size 128 --bf16" },
      { text: "rlab run --card r0010-smoke-run-and-vram-time --target hpc-nour --full", at: minAgo(30), hint: null, file: "/projects/lpl/rlab run --card r0010-smoke-run-and-vram-time --target hpc-nour --full" },
      { text: "squeue -j 797791 -o '%i %T %M'", at: minAgo(29), hint: null, file: "/projects/lpl/squeue -j 797791 -o '%i %T %M'" },
    ],
    file: null,
    facts: [],
  },
  {
    id: "e8",
    kind: "files",
    tone: "neutral",
    title: "Wrote 3 files",
    detail: "train_lpl.py, probe_eval.py, smoke_bf16.yaml",
    detailMono: false,
    at: minAgo(36),
    from: minAgo(41),
    items: [
      { text: "src/lpl/train_lpl.py", at: minAgo(41), hint: "sha256:4a91c0f8", file: "/projects/lpl/src/lpl/train_lpl.py" },
      { text: "src/lpl/probe_eval.py", at: minAgo(38), hint: "sha256:9e31b20d", file: "/projects/lpl/src/lpl/probe_eval.py" },
      { text: "configs/smoke_bf16.yaml", at: minAgo(36), hint: "sha256:7f128aa4", file: "/projects/lpl/configs/smoke_bf16.yaml" },
    ],
    file: null,
    facts: [],
  },
  {
    id: "e7",
    kind: "agent",
    tone: "agent",
    title: "Configured 8-layer LPL ConvNet smoke run with bf16 mixed precision",
    detail: "Peak VRAM dropped to 2.19 GiB at batch size 128; submitting the 3-epoch full smoke run to hpc-nour.",
    detailMono: false,
    at: minAgo(43),
    from: null,
    items: [],
    file: null,
    facts: [{ label: "Session", value: "claude-opus · turn 14", mono: true, tone: null }],
  },
  {
    id: "e5",
    kind: "you",
    tone: "accent",
    title: "Which batch size should we use for the 8 GiB smoke budget?",
    detail: "You answered: Start with 128 and enable bf16 mixed precision",
    detailMono: false,
    at: minAgo(48),
    from: null,
    items: [],
    file: null,
    facts: [
      { label: "Question", value: "Which batch size should we use for the 8 GiB smoke budget?", mono: false, tone: null },
      { label: "Your answer", value: "Start with 128 and enable bf16 mixed precision", mono: false, tone: "accent" },
    ],
  },
  {
    id: "e3",
    kind: "estimate",
    tone: "info",
    title: "Estimated 35 min left on this step",
    detail: "3 epochs on hpc-nour plus layer-wise linear probe evaluation",
    detailMono: false,
    at: minAgo(52),
    from: null,
    items: [],
    file: null,
    facts: [],
  },
];

const checkKeyLines: EventLine[] = [
  {
    id: "e16",
    kind: "check",
    tone: "danger",
    title: "Independent check #1 failed — 2 findings",
    detail: "Codex found 1 blocker and 1 major issue in probe evaluation and config logging.",
    detailMono: false,
    at: minAgo(6),
    from: null,
    items: [],
    file: null,
    facts: [
      { label: "Checker", value: "Codex", mono: false, tone: null },
      { label: "Blocker", value: "src/lpl/probe_eval.py:118 — validation split reused for probe fitting", mono: false, tone: "danger" },
      { label: "Major", value: "src/lpl/train_lpl.py:204 — layer 8 dead_frac exceeds 25% threshold", mono: false, tone: "warning" },
    ],
  },
  {
    id: "e15",
    kind: "gate",
    tone: "danger",
    title: "Gate G4 failed — independent check",
    detail: "Independent check #1 reported a blocker finding",
    detailMono: false,
    at: minAgo(6),
    from: null,
    items: [],
    file: null,
    facts: [{ label: "Reason", value: "Probe accuracy was fitted and scored on the same validation fold.", mono: false, tone: "danger" }],
  },
];

const timelines: Record<TimelineFilter, TimelineSection[]> = {
  key: [
    { id: "s1", step: "check", title: "Independent check", round: 1, from: minAgo(12), to: minAgo(6), lines: checkKeyLines },
    { id: "s0", step: "work", title: "Work", round: 1, from: minAgo(55), to: minAgo(18), lines: workKeyLines },
  ],
  messages: [{ id: "s0", step: "work", title: "Work", round: 1, from: minAgo(55), to: minAgo(18), lines: [workKeyLines[4]!, workKeyLines[5]!] }],
  commands: [
    {
      id: "s0",
      step: "work",
      title: "Work",
      round: 1,
      from: minAgo(34),
      to: minAgo(29),
      lines: workKeyLines[2]!.items
        .slice()
        .reverse()
        .map((item, idx) => ({
          id: `cmd-${idx}`,
          kind: "commands" as const,
          tone: "neutral" as const,
          title: item.text,
          detail: null,
          detailMono: true,
          at: item.at,
          from: null,
          items: [],
          file: null,
          facts: [],
        })),
    },
  ],
  files: [
    {
      id: "s0",
      step: "work",
      title: "Work",
      round: 1,
      from: minAgo(41),
      to: minAgo(36),
      lines: workKeyLines[3]!.items
        .slice()
        .reverse()
        .map((item, idx) => ({
          id: `file-${idx}`,
          kind: "files" as const,
          tone: "neutral" as const,
          title: `Wrote ${item.text}`,
          detail: item.hint,
          detailMono: true,
          at: item.at,
          from: null,
          items: [],
          file: item.file,
          facts: [],
        })),
    },
  ],
  everything: [
    { id: "s1", step: "check", title: "Independent check", round: 1, from: minAgo(12), to: minAgo(6), lines: checkKeyLines },
    {
      id: "s0",
      step: "work",
      title: "Work",
      round: 1,
      from: minAgo(58),
      to: minAgo(18),
      lines: [
        ...workKeyLines,
        {
          id: "e1",
          kind: "reads",
          tone: "neutral",
          title: "Read 2 files",
          detail: "lpl_paper_notes.md, stl10_loader.py",
          detailMono: false,
          at: minAgo(56),
          from: minAgo(58),
          items: [
            { text: "docs/lpl_paper_notes.md", at: minAgo(58), hint: null, file: "/projects/lpl/docs/lpl_paper_notes.md" },
            { text: "src/lpl/stl10_loader.py", at: minAgo(56), hint: null, file: "/projects/lpl/src/lpl/stl10_loader.py" },
          ],
          file: null,
          facts: [],
        },
      ],
    },
  ],
};

export function timelineFor(cardId: string, cardTitle: string, filter: TimelineFilter): TimelineView {
  if (cardId === "r0011-full-convnet-reproduction") {
    return { cardId, cardTitle, filter, filters: [], sections: [], events: 0 };
  }
  const filters: { filter: TimelineFilter; label: string; count: number }[] = [
    { filter: "key", label: "Key events", count: timelines.key.reduce((n, s) => n + s.lines.length, 0) },
    { filter: "messages", label: "Messages", count: timelines.messages.reduce((n, s) => n + s.lines.length, 0) },
    { filter: "commands", label: "Commands", count: timelines.commands.reduce((n, s) => n + s.lines.length, 0) },
    { filter: "files", label: "Files", count: timelines.files.reduce((n, s) => n + s.lines.length, 0) },
    { filter: "everything", label: "Everything", count: timelines.everything.reduce((n, s) => n + s.lines.length, 0) },
  ];
  return { cardId, cardTitle, filter, filters, sections: timelines[filter], events: 18 };
}
