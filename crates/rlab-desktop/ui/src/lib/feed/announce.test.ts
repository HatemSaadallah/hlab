import { describe, expect, it } from "vitest";
import type { WaitingQuestionView } from "$lib/ipc/bindings";
import { createAnnouncer } from "./announce";
import { forgetSettled, questionKey } from "./waiting";

const waiting = (requestId: string, text: string, card = "e1"): WaitingQuestionView => ({
  card,
  from: card === "e1" ? "The lead" : "Probe analysis",
  requestId,
  question: { text, header: null, options: [] },
});

describe("createAnnouncer", () => {
  it("announces each request once", () => {
    const sent: string[] = [];
    const announce = createAnnouncer((title, body) => sent.push(`${title}: ${body}`));
    announce([waiting("a", "Which split?")]);
    announce([waiting("a", "Which split?"), waiting("b", "More seeds?")]);
    announce([waiting("b", "More seeds?")]);
    expect(sent).toEqual(["The lead asks: Which split?", "The lead asks: More seeds?"]);
  });

  it("announces two agents' questions that share a request id", () => {
    const sent: string[] = [];
    const announce = createAnnouncer((title) => sent.push(title));
    announce([waiting("ask:1", "Which split?")]);
    announce([waiting("ask:1", "Which split?"), waiting("ask:1", "More seeds?", "e2")]);
    expect(sent).toEqual(["The lead asks", "Probe analysis asks"]);
  });

  it("announces a restarted session's question that reuses an answered one's id", () => {
    const sent: string[] = [];
    const announce = createAnnouncer((_, body) => sent.push(body));
    announce([waiting("ask:1", "Which split?")]);
    announce([]);
    announce([waiting("ask:1", "Freeze the encoder?")]);
    expect(sent).toEqual(["Which split?", "Freeze the encoder?"]);
  });
});

describe("forgetSettled", () => {
  it("keeps only the questions still waiting", () => {
    const keys = new Set([questionKey(waiting("ask:1", "")), questionKey(waiting("ask:2", ""))]);
    forgetSettled(keys, [waiting("ask:2", "")]);
    expect([...keys]).toEqual([questionKey(waiting("ask:2", ""))]);
  });

  it("tells the same request id on two cards apart", () => {
    expect(questionKey(waiting("ask:1", ""))).not.toBe(questionKey(waiting("ask:1", "", "e2")));
  });
});
