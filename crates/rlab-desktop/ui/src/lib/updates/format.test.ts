import { describe, expect, it } from "vitest";
import type { UpdateView } from "$lib/ipc/bindings";
import { downloadText, statusText } from "./format";

const base: UpdateView = {
  currentVersion: "0.3.0",
  installKind: "Linux AppImage",
  how: "",
  check: true,
  installAutomatically: true,
  prefsProblem: null,
  phase: "idle",
  checkedAt: null,
  release: null,
  progress: null,
  badge: null,
  canCheck: true,
  action: null,
  waiting: null,
  manual: null,
  error: null,
  releasePage: "https://example.test/releases/latest",
  justUpdated: null,
};

const release = { version: "0.4.0", notes: null, publishedAt: null };

describe("downloadText", () => {
  it("shows a percentage when the size is known", () => {
    expect(downloadText(0.421)).toBe("Downloading… 42%");
    expect(downloadText(1.2)).toBe("Downloading… 100%");
  });
  it("leaves the number out when the size is unknown", () => {
    expect(downloadText(null)).toBe("Downloading…");
  });
});

describe("statusText", () => {
  const now = 10_000;
  it("says when an up-to-date check happened", () => {
    expect(statusText({ ...base, phase: "up-to-date", checkedAt: now - 240 }, now)).toBe("Assay 0.3.0 is the newest version · checked 4 min ago");
  });
  it("says checks are off before any check", () => {
    expect(statusText({ ...base, check: false }, now)).toBe("Automatic checks are off");
    expect(statusText(base, now)).toBe("Not checked yet");
  });
  it("names the new version while it downloads and installs", () => {
    expect(statusText({ ...base, phase: "downloading", progress: 0.5, release }, now)).toBe("Downloading… 50% Assay 0.4.0");
    expect(statusText({ ...base, phase: "installed", release }, now)).toBe("Assay 0.4.0 is installed. Restart Assay to use it.");
  });
  it("tells a failed check from a failed download", () => {
    expect(statusText({ ...base, phase: "failed", checkedAt: now }, now)).toBe("The last check failed · checked just now");
    expect(statusText({ ...base, phase: "failed", release }, now)).toBe("Assay 0.4.0 is available, but the last step failed");
  });
});
