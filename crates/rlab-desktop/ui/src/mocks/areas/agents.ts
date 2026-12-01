// Fake agents for browser tests: substep feeds, the project chat, the activity list and
// questions. `window.rlabAgentsMock` lets a test make an agent ask something or hit its
// usage limit; nothing asks on its own, so other areas' screens stay unobstructed.
import type {
  ActivityRowView,
  ActivitySummary,
  AgentAction,
  ChatAttachment,
  Backend,
  ChatEntry,
  PendingRequest,
  StatusCard,
  WaitingQuestionView,
} from "$lib/ipc/bindings";
import { initialFeeds, initialPanel, LEAD, now, status, unknownFeed } from "../agents/data";
import { changed } from "../changed";
import type { Handler } from "../install";
import { handlers as shell } from "./shell";

let feeds = initialFeeds();
let panel = initialPanel();
let questions: WaitingQuestionView[] = [];

const working = (headline = "Thinking", who = "Its agent"): StatusCard =>
  status("working", headline, `${who} is working. You can add context or interrupt it.`, { since: now() });
const feedOf = (cardId: string) => (feeds[cardId] ??= unknownFeed(cardId));
const titleOf = (agent: string) => (agent === LEAD ? "The lead" : (feeds[agent]?.title ?? agent));

/** A reply a moment later, as a real agent would stream one. */
function replyLater(entries: ChatEntry[], done: () => void, text: string) {
  setTimeout(() => {
    entries.push({ kind: "agent", text });
    done();
    changed();
  }, 900);
}

function withFiles(text: string, attachments: string[]): string {
  if (attachments.length === 0) return text;
  return `${text || "Please inspect the attached files."}\n\nAttached: ${attachments.map((path) => path.split("/").pop()).join(", ")}`;
}

function sendToSubstep({ cardId, text, attachments }: Record<string, unknown>) {
  const message = withFiles(String(text).trim(), attachments as string[]);
  if (!message) return false;
  const feed = feedOf(cardId as string);
  feed.entries.push({ kind: "user", text: message });
  feed.hasSession = true;
  if (feed.toggle !== null) {
    feed.status = working();
    feed.toggle = "stop";
    feed.canInterrupt = true;
    feed.canContinue = false;
  }
  replyLater(feed.entries, () => {
    if (feed.status.kind === "working") {
      feed.status = status("idle", "Waiting for your message", "Its agent finished its turn and waits for you.");
      feed.canInterrupt = false;
      feed.canContinue = true;
    }
  }, "Noted. I'll take that into account for the rest of this step.");
  changed();
  return true;
}

function leadAction(action: AgentAction) {
  const controls = panel.composer;
  if (action.kind === "stop" && controls) {
    controls.running = false;
    panel.status = status("stopped", "Stopped", "Start it again to continue the same conversation.");
  } else if (action.kind === "start" && controls) {
    controls.running = true;
    panel.status = status("idle", "Waiting for your message", "The lead finished its turn and waits for you.");
  } else if (action.kind === "switch-model") {
    panel.models = panel.models.map((choice) => ({ ...choice, selected: choice.id === action.model }));
    panel.entries.push({ kind: "notice", text: "Session restarted.", error: false });
  } else if (action.kind === "switch-effort") {
    panel.efforts = panel.efforts.map((choice) => ({ ...choice, selected: choice.id === action.effort }));
  } else if (action.kind === "snooze") {
    panel.limit = { kind: "snoozed", until: now() + 2 * 3600 };
    panel.status = status("snoozed", "Snoozed", "It resumes on its own when the usage limit resets.", { until: now() + 2 * 3600 });
  } else if (action.kind === "cancel-snooze" || action.kind === "continue-with") {
    panel.limit = null;
    panel.status = status("idle", "Waiting for your message", "The lead finished its turn and waits for you.");
    if (action.kind === "continue-with") panel.entries.push({ kind: "notice", text: `Handed off to ${action.backend === "codex" ? "Codex" : "AGY"}.`, error: false });
  }
}

function substepAction(cardId: string, action: AgentAction) {
  const feed = feedOf(cardId);
  if (action.kind === "stop") {
    feed.status = status("stopped", "Stopped", "Start it again to continue the same conversation.");
    feed.toggle = "start";
    feed.canInterrupt = false;
    feed.canContinue = false;
    feed.entries.push({ kind: "notice", text: "Session stopped. Start it again to resume the conversation.", error: false });
  } else if (action.kind === "start" || action.kind === "continue") {
    feed.status = working();
    feed.toggle = "stop";
    feed.canInterrupt = true;
    feed.canContinue = false;
    feed.hasSession = true;
  } else if (action.kind === "interrupt") {
    feed.status = status("idle", "Waiting for your message", "Its agent finished its turn and waits for you.");
    feed.canInterrupt = false;
    feed.canContinue = true;
  }
}

function agentAction({ cardId, action }: Record<string, unknown>) {
  if (cardId === LEAD) leadAction(action as AgentAction);
  else substepAction(cardId as string, action as AgentAction);
  changed();
  return null;
}

function submitChat({ text, attachments }: Record<string, unknown>) {
  const controls = panel.composer;
  if (panel.pending || !controls) return false;
  const message = withFiles(String(text).trim(), attachments as string[]);
  if (!message) {
    if (controls.running) return false;
    leadAction({ kind: "start" });
    changed();
    return true;
  }
  panel.entries.push({ kind: "user", text: message });
  controls.running = true;
  controls.canInterrupt = true;
  panel.status = working("Thinking", "The lead");
  replyLater(panel.entries, () => {
    controls.canInterrupt = false;
    panel.status = status("idle", "Waiting for your message", "The lead finished its turn and waits for you.");
  }, "Here is what I found:\n\n1. The **smoke run** fits in 6.1 GiB.\n2. The full run needs about `3 h 20 min`.");
  changed();
  return true;
}

function settle(cardId: string, requestId: string, answer: string | null) {
  const asked = (waiting: WaitingQuestionView) => waiting.card === cardId && waiting.requestId === requestId;
  const question = questions.find(asked);
  questions = questions.filter((waiting) => !asked(waiting));
  const holder = cardId === LEAD ? panel : feedOf(cardId);
  if (holder.pending?.requestId !== requestId) throw "That request was already answered.";
  if (answer !== null && question) holder.entries.push({ kind: "question", text: question.question.text, answer });
  holder.pending = null;
  holder.status = working("Thinking", cardId === LEAD ? "The lead" : "Its agent");
  changed();
  return null;
}

function answerQuestion({ cardId, requestId, typed, selected, attachments }: Record<string, unknown>) {
  const files = attachments as string[];
  const answer = String(typed).trim() || (selected as string | null) || "";
  if (!answer && files.length === 0) throw "Pick an option or write an answer first.";
  return settle(cardId as string, requestId as string, withFiles(answer, files));
}

function activitySummary(): ActivitySummary {
  const rows: ActivityRowView[] = [];
  for (const waiting of questions) rows.push({ agent: waiting.card, title: titleOf(waiting.card), kind: "needs-you", detail: "Waiting for your answer", since: null });
  if (panel.limit?.kind === "reached") rows.push({ agent: LEAD, title: "The lead", kind: "limit-reached", detail: "Stopped by its usage limit", since: null });
  const agents: [string, StatusCard][] = [[LEAD, panel.status], ...Object.entries(feeds).map(([id, feed]): [string, StatusCard] => [id, feed.status])];
  for (const [agent, card] of agents) {
    if (card.kind === "working") rows.push({ agent, title: titleOf(agent), kind: "working", detail: card.headline, since: card.since });
  }
  for (const [agent, feed] of Object.entries(feeds)) {
    if (feed.status.kind === "being-checked") rows.push({ agent, title: feed.title, kind: "checking", detail: "The independent checker is reviewing it", since: null });
  }
  const count = (kind: ActivityRowView["kind"]) => rows.filter((row) => row.kind === kind).length;
  return {
    working: count("working"),
    needYou: count("needs-you") + count("limit-reached"),
    checks: count("checking"),
    queued: 0,
    limitReached: panel.limit?.kind === "reached",
    gpu: { name: "NVIDIA GeForce RTX 4060 Laptop GPU", utilPercent: 87, usedGib: 6.1, totalGib: 8 },
    rows,
    leadNeedsYou: panel.pending !== null || panel.limit?.kind === "reached",
  };
}

/** `requestId` as AGY gives it: numbered from 1 in each session, so two agents can share one. */
function ask(card: string, text = "Should the probes use a stratified split?", requestId = `q${questions.length + 1}-${card}`) {
  const question = {
    text,
    header: "Evaluation",
    options: [
      { label: "Stratified (Recommended)", shown: "Stratified", description: "Keeps the ten classes balanced in every fold.", recommended: true },
      { label: "Random", shown: "Random", description: "Simpler, but small classes may be missing from a fold.", recommended: false },
    ],
  };
  questions.push({ card, from: titleOf(card), requestId, question });
  const pending: PendingRequest = { kind: "question", requestId, question };
  const holder = card === LEAD ? panel : feedOf(card);
  holder.pending = pending;
  holder.status = status("needs-you", "Needs your answer", "It asked something only you can decide. Answer it below.");
  if ("canContinue" in holder) {
    holder.canContinue = false;
    holder.canInterrupt = false;
  }
  changed();
}

function askPermission(card: string) {
  const holder = card === LEAD ? panel : feedOf(card);
  holder.pending = {
    kind: "permission",
    requestId: `p-${card}`,
    action: "Running a command",
    input: JSON.stringify({ command: "rm -rf runs/r3/checkpoints", description: "Free disk space" }, null, 2),
  };
  holder.status = status("needs-you", "Needs your answer", "It asked something only you can decide. Answer it below.");
  if ("canContinue" in holder) {
    holder.canContinue = false;
    holder.canInterrupt = false;
  }
  changed();
}

function hitLimit() {
  panel.limit = {
    kind: "reached",
    backend: "Claude",
    resetsAt: now() + 3 * 3600 + 20 * 60,
    options: [
      { backend: "codex", label: "Codex", atLimitUntil: null },
      // AGY ran out of quota earlier too, as on 2026-11-28.
      { backend: "agy", label: "AGY", atLimitUntil: now() + 2 * 3600 },
    ],
    detail: "This agent and every other agent on Claude that reached the limit carry on with Codex or AGY, with a handoff. Agents that start before Claude resets follow; afterwards they go back to Claude.",
  };
  panel.usage = { fiveHour: 1, sevenDay: 0.81, resetsAt: now() + 3 * 3600 + 20 * 60 };
  panel.status = status("limit-reached", "Usage limit reached", "Continue on another backend, or snooze until the limit resets.");
  changed();
}

function breakHistory(card: string) {
  const holder = card === LEAD ? panel : feedOf(card);
  holder.entries = [];
  holder.historyError = "The saved conversation could not be read: line 3: expected value";
  changed();
}

function reset() {
  feeds = initialFeeds();
  panel = initialPanel();
  questions = [];
  changed();
}

declare global {
  interface Window {
    rlabAgentsMock?: { ask: typeof ask; askPermission: typeof askPermission; hitLimit: typeof hitLimit; breakHistory: typeof breakHistory; reset: typeof reset };
  }
}
window.rlabAgentsMock = { ask, askPermission, hitLimit, breakHistory, reset };

const backendLabel: Record<Backend, string> = { claude: "Claude", codex: "Codex", agy: "AGY" };

export const handlers: Record<string, Handler> = {
  substep_feed: ({ cardId, all }) => {
    const feed = feedOf(cardId as string);
    if (!all || feed.earlier === 0) return feed;
    const older: ChatEntry[] = Array.from({ length: feed.earlier }, (_, n) => ({ kind: "tool", description: `Reading notes ${n + 1}.md`, detail: `notes/${n + 1}.md`, input: null, output: null, state: "done", nested: false }));
    return { ...feed, earlier: 0, entries: [...older, ...feed.entries] };
  },
  chat_panel: () => panel,
  activity_summary: activitySummary,
  waiting_questions: () => questions,
  send_to_substep: sendToSubstep,
  submit_chat: submitChat,
  agent_action: agentAction,
  answer_question: answerQuestion,
  resolve_request: ({ cardId, requestId }) => settle(cardId as string, requestId as string, null),
  reopen_substep: ({ cardId, note }) => {
    const feed = feedOf(cardId as string);
    feed.entries.push({ kind: "user", text: String(note) });
    Object.assign(feed, { status: working(), toggle: "stop", canReopen: false, canInterrupt: true, composerHint: null });
    changed();
    return null;
  },
  set_substep_backend: ({ cardId, backend }) => {
    const feed = feedOf(cardId as string);
    if (feed.toggle === "stop") feed.runsOn.pending = `Switches to ${backendLabel[backend as Backend]} when this turn ends`;
    else feed.runsOn.current = backend as Backend;
    changed();
    return null;
  },
  retry_check: ({ cardId }) => {
    const feed = feedOf(cardId as string);
    feed.check = { error: null, running: true };
    feed.status = status("being-checked", "Being checked", "Its work is done. The independent checker is reviewing it.");
    changed();
    return null;
  },
  skip_check: ({ cardId }) => {
    const feed = feedOf(cardId as string);
    Object.assign(feed, { check: null, toggle: null, canReopen: true });
    feed.status = status("done-unchecked", "Done without its check", "Marked done without its independent check. Reopen it to change the work.");
    changed();
    return null;
  },
  describe_chat_attachments: ({ paths }): ChatAttachment[] =>
    [...new Set(paths as string[])].map((path) => ({ path, name: path.split("/").pop() ?? path, image: /\.(png|jpe?g|gif|svg|webp)$/i.test(path) })),
  paste_clipboard_image: (): ChatAttachment => ({
    path: "/data/project/.rlab/state/pasted/pasted-1795900000000.png",
    name: "pasted-1795900000000.png",
    image: true,
  }),
  jump_to_agent: ({ agent }) => {
    if (agent === LEAD) return "chat";
    shell.select_card?.({ cardId: agent });
    return "card";
  },
  "plugin:opener|open_url": () => null,
  "plugin:notification|is_permission_granted": () => true,
};
