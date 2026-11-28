import { describe, expect, it } from "vitest";
import type { WaitingQuestionView } from "$lib/ipc/bindings";
import { createAnnouncer } from "./announce";

const waiting = (requestId: string, text: string): WaitingQuestionView => ({
  card: "e1",
  from: "The lead",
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
});
