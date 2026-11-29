import { beforeEach, describe, expect, it } from "vitest";
import { openSettings, ui } from "./ui.svelte";

describe("openSettings", () => {
  beforeEach(() => {
    ui.settingsOpen = false;
    ui.settingsTab = "agent";
  });

  it("opens on the Agent tab, or on the tab asked for", () => {
    openSettings();
    expect(ui.settingsTab).toBe("agent");
    openSettings("appearance");
    expect(ui.settingsTab).toBe("appearance");
  });

  it("keeps the tab being read when it is already open", () => {
    openSettings("checker");
    openSettings();
    expect(ui.settingsTab).toBe("checker");
  });
});
