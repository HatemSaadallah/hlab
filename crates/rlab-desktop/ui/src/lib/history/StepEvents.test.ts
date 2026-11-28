import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EventLine, StepEventsView } from "$lib/ipc/bindings";
import { ui } from "$lib/shell/ui.svelte";

const { stepEvents } = vi.hoisted(() => ({
  stepEvents: vi.fn<() => Promise<{ status: "ok"; data: StepEventsView }>>(),
}));

vi.mock("$lib/ipc/bindings", () => ({
  commands: { stepEvents },
  events: { changed: { listen: vi.fn(() => Promise.resolve(() => {})) } },
}));

import StepEvents from "./StepEvents.svelte";

const line = (id: string, title: string, at: number): EventLine => ({
  id,
  kind: "run",
  tone: "success",
  title,
  detail: null,
  detailMono: false,
  at,
  from: null,
  items: [],
  facts: [],
});

describe("StepEvents", () => {
  beforeEach(() => {
    ui.tab = "playbook";
    stepEvents.mockReset();
  });

  afterEach(() => cleanup());

  it("shows the step's latest key events and opens the Timeline tab", async () => {
    stepEvents.mockResolvedValue({
      status: "ok",
      data: {
        lines: [
          line("e2", "Full run r4 succeeded on Nour's HPC", 1795894600),
          line("e1", "Wrote 12 files", 1795894500),
        ],
        more: 4,
      },
    });

    render(StepEvents, { props: { cardId: "r0010", stepId: "work" } });

    expect(await screen.findByText("Full run r4 succeeded on Nour's HPC")).toBeTruthy();
    expect(screen.getByText("Wrote 12 files")).toBeTruthy();

    const open = screen.getByRole("button", { name: /4 more · Open in Timeline/ });
    await fireEvent.click(open);
    expect(ui.tab).toBe("timeline");
  });
});
