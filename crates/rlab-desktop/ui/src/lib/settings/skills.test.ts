import { describe, expect, it } from "vitest";
import type { SkillsForm } from "$lib/ipc/bindings";
import { countOn, isOn, skillTitle, toggled } from "./skills";

const form: SkillsForm = {
  lead: ["superpowers/systematic-debugging"],
  planner: [],
  substeps: ["superpowers/test-driven-development"],
  checker: [],
};

describe("toggled", () => {
  it("switches one skill on for one role and keeps the ids sorted", () => {
    const next = toggled(form, "lead", "project/project-rules", true);
    expect(next.lead).toEqual(["project/project-rules", "superpowers/systematic-debugging"]);
    expect(next.substeps).toEqual(form.substeps);
    expect(form.lead).toEqual(["superpowers/systematic-debugging"]);
  });

  it("switches a skill off and never lists it twice", () => {
    expect(toggled(form, "lead", "superpowers/systematic-debugging", false).lead).toEqual([]);
    expect(toggled(form, "lead", "superpowers/systematic-debugging", true).lead).toEqual(["superpowers/systematic-debugging"]);
  });
});

describe("isOn and countOn", () => {
  it("read the form per role", () => {
    expect(isOn(form, "substeps", "superpowers/test-driven-development")).toBe(true);
    expect(isOn(form, "checker", "superpowers/test-driven-development")).toBe(false);
    expect(countOn(form, "lead", ["superpowers/systematic-debugging", "x/y"])).toBe(1);
  });
});

describe("skillTitle", () => {
  it("reads like a name", () => {
    expect(skillTitle("test-driven-development")).toBe("Test-driven development");
    expect(skillTitle("using-git-worktrees")).toBe("Using git worktrees");
    expect(skillTitle("project_rules")).toBe("Project rules");
    expect(skillTitle("")).toBe("");
  });
});
