import { expect, test, type Page } from "@playwright/test";

const shot = (name: string) => (name.startsWith("revision-") ? `e2e/screenshots/${name}.png` : `e2e/screenshots/create-${name}.png`);
const REVIEW = "/e2e/harness/plan-review.html";

/** Save a screenshot after CSS and Svelte transitions settle, so fades and slides are complete. */
async function snap(page: Page, name: string) {
  await page.evaluate(async () => {
    await new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())));
    for (const animation of document.getAnimations()) {
      if (animation.effect?.getComputedTiming().iterations !== Infinity) animation.finish();
    }
    await new Promise<void>((done) => requestAnimationFrame(() => done()));
  });
  await page.screenshot({ path: shot(name), animations: "disabled" });
}

/** Open the window over a project and wait until it has drawn, so key presses land. */
async function openProject(page: Page, query = "") {
  await page.goto(`/${query}`);
  await expect(page.getByRole("tab", { name: "Playbook" })).toBeVisible();
}

async function callsTo(page: Page, command: string) {
  return page.evaluate((name) => (window as unknown as { createCalls: { command: string; args: Record<string, unknown> }[] }).createCalls.filter((call) => call.command === name), command);
}

test.describe("new project", () => {
  test("without a project the welcome page offers to create or open one", async ({ page }) => {
    await page.goto("/?create=none");
    await expect(page.getByRole("heading", { name: "Welcome to rlab" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Cancel" })).toHaveCount(0);
    await expect(page.getByText("open now")).toHaveCount(0);
    await expect(page.getByRole("list", { name: "Recent projects" }).getByRole("button")).toHaveCount(3);
    await expect(page.getByPlaceholder("Project folder path")).toHaveValue("~/research/new-project");
    await snap(page, "welcome");
  });

  test("typing replaces only the suggested name, never the shared parent folder", async ({ page }) => {
    await page.goto("/?create=none");
    const folder = page.getByPlaceholder("Project folder path");
    await expect(folder).toHaveValue("~/research/new-project");
    await expect(folder).toBeFocused();
    await page.keyboard.type("lpl-stl10");
    await expect(folder).toHaveValue("~/research/lpl-stl10");
  });

  test("the folder new projects go in is refused as a project", async ({ page }) => {
    await page.goto("/?create=none");
    await page.getByPlaceholder("Project folder path").fill("~/research/");
    await page.getByRole("button", { name: "Create project" }).click();
    await expect(page.getByRole("alert")).toContainText("is where your projects go");
    expect(await callsTo(page, "create_project")).toHaveLength(1);
  });

  test("a folder that already holds files is set up only after confirming what Assay writes", async ({ page }) => {
    await page.goto("/?create=none");
    await page.getByPlaceholder("Project folder path").fill("/home/researcher/code/lpl-scripts");
    await page.getByRole("button", { name: "Create project" }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("Set up a research project in “lpl-scripts”?");
    await expect(confirm).toContainText("commits the 14 files already there");
    await snap(page, "confirm-setup");
    await confirm.getByRole("button", { name: "Set up project" }).click();
    await expect(page.getByRole("heading", { name: "What should we research?" })).toBeVisible();
    const calls = await callsTo(page, "create_project");
    expect(calls.map((call) => call.args.confirmed)).toEqual([false, true]);
  });

  test("opening a folder that is not a project asks first, and cancelling writes nothing", async ({ page }) => {
    await page.goto("/?create=none");
    await page.getByRole("list", { name: "Recent projects" }).getByRole("button", { name: /ViT probing/ }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("Set up a research project in “vit-probing”?");
    await confirm.getByRole("button", { name: "Cancel" }).click();
    await expect(confirm).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "Welcome to rlab" })).toBeVisible();
    expect(await callsTo(page, "open_folder")).toHaveLength(1);
    expect(await callsTo(page, "create_project")).toHaveLength(0);
  });

  test("an empty folder path is refused next to the field", async ({ page }) => {
    await page.goto("/?create=none");
    await page.getByPlaceholder("Project folder path").fill("");
    await page.getByRole("button", { name: "Create project" }).click();
    await expect(page.getByRole("alert")).toHaveText("Enter the folder path for the new project.");
    await snap(page, "new-project-error");
  });

  test("creating a project goes straight to its first prompt", async ({ page }) => {
    await page.goto("/?create=none");
    await page.getByRole("button", { name: "Browse…" }).click();
    await expect(page.getByPlaceholder("Project folder path")).toHaveValue("/home/researcher/research/lpl-stl10");
    await page.getByPlaceholder("Project folder path").press("Enter");
    await expect(page.getByRole("heading", { name: "What should we research?" })).toBeVisible();
    await expect(page.getByText("Your first workflow")).toBeVisible();
    await expect(page.getByRole("region", { name: "How it works" })).toBeVisible();
    await snap(page, "first-prompt");
  });

  test("Ctrl+N opens the page over a project, and Escape leaves it", async ({ page }) => {
    await openProject(page);
    await page.keyboard.press("Control+n");
    await expect(page.getByRole("heading", { name: "Start a new project" })).toBeVisible();
    await expect(page.getByText("open now")).toBeVisible();
    await snap(page, "new-project");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("tab", { name: "Playbook" })).toBeVisible();
  });
});

test.describe("plan from prompt", () => {
  test("an empty project opens the composer, and a starter fills it in", async ({ page }) => {
    await page.goto("/?create=empty");
    const prompt = page.getByRole("textbox", { name: "What to research" });
    await expect(prompt).toBeFocused();
    await expect(page.getByRole("button", { name: "Generate plan" })).toBeDisabled();
    await snap(page, "prompt-empty");
    await page.getByRole("button", { name: "Reproduce a paper" }).click();
    await expect(prompt).toHaveValue(/^Reproduce the main result of <paper title or link>/);
    await page.keyboard.type("Lipshutz et al. 2023");
    await expect(prompt).toHaveValue(/^Reproduce the main result of Lipshutz et al\. 2023\./);
  });

  test("attached files show as image and file chips and reach the planner", async ({ page }) => {
    await page.goto("/?create=empty");
    await page.getByRole("textbox", { name: "What to research" }).fill("Reproduce LPL on STL-10 and compare the per-layer probes with Table 2.");
    await page.getByRole("button", { name: "Attach files" }).click();
    const chips = page.getByRole("list", { name: "Attached files" });
    await expect(chips.getByRole("listitem")).toHaveCount(2);
    await expect(chips.getByLabel("Image")).toHaveCount(1);
    await expect(chips.getByLabel("File")).toHaveCount(1);
    await page.getByRole("button", { name: "Attach files" }).click();
    await expect(chips.getByRole("listitem")).toHaveCount(2);
    await snap(page, "prompt-filled");
    await page.emulateMedia({ colorScheme: "light" });
    await page.evaluate(() => (document.documentElement.dataset.theme = "light"));
    await snap(page, "prompt-filled-light");
    await page.evaluate(() => (document.documentElement.dataset.theme = "dark"));
    await chips.getByRole("button", { name: "Remove table2.png" }).click();
    await expect(chips.getByRole("listitem")).toHaveCount(1);
    await page.getByRole("textbox", { name: "What to research" }).press("Control+Enter");
    await expect(page.getByRole("tab", { name: "Playbook" })).toBeVisible();
    const sent = await callsTo(page, "create_plan");
    expect(sent.at(-1)?.args).toEqual({ prompt: "Reproduce LPL on STL-10 and compare the per-layer probes with Table 2.", attachments: ["/home/researcher/papers/lpl-2023.pdf"] });
  });

  test("Ctrl+Shift+P opens the composer over a project, and Escape cancels", async ({ page }) => {
    await openProject(page);
    await page.keyboard.press("Control+Shift+P");
    await expect(page.getByRole("heading", { name: "What should we research?" })).toBeVisible();
    await expect(page.getByText("New plan", { exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("tab", { name: "Playbook" })).toBeVisible();
  });

  test("while a plan is being drafted, the composer says why it cannot start another", async ({ page }) => {
    await openProject(page, "?create=blocked");
    await page.keyboard.press("Control+Shift+P");
    await expect(page.getByRole("status").filter({ hasText: "is still being planned" })).toBeVisible();
    await page.getByRole("textbox", { name: "What to research" }).fill("Another idea");
    await expect(page.getByRole("button", { name: "Generate plan" })).toBeDisabled();
    await snap(page, "prompt-blocked");
  });
});

test.describe("menus and the command palette", () => {
  test("Ctrl+K lists every action and stopping all agents asks first", async ({ page }) => {
    await openProject(page);
    await page.keyboard.press("Control+k");
    const palette = page.getByRole("dialog", { name: "Command palette" });
    await expect(palette.getByRole("option")).toHaveCount(15);
    await snap(page, "palette");
    await page.keyboard.type("stop all");
    await expect(palette.getByRole("option").first()).toContainText("Stop all agents");
    await page.keyboard.press("Enter");
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("Stop all agents?");
    await snap(page, "confirm-stop");
    await confirm.getByRole("button", { name: "Stop all agents" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Stopped 3 agents." })).toBeVisible();
    expect(await callsTo(page, "stop_all_agents")).toHaveLength(1);
  });

  test("abandoning the workflow can be cancelled, then confirmed", async ({ page }) => {
    await openProject(page);
    const palette = page.getByRole("dialog", { name: "Command palette" });
    await page.keyboard.press("Control+k");
    await palette.getByRole("combobox").fill("abandon");
    await expect(palette.getByRole("option").first()).toContainText("Abandon workflow");
    await palette.getByRole("combobox").press("Enter");
    await page.getByRole("alertdialog").getByRole("button", { name: "Cancel" }).click();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    expect(await callsTo(page, "abandon_workflow")).toHaveLength(0);
    await page.keyboard.press("Control+k");
    await palette.getByRole("combobox").fill("abandon");
    await expect(palette.getByRole("option").first()).toContainText("Abandon workflow");
    await palette.getByRole("combobox").press("Enter");
    await page.getByRole("alertdialog").getByRole("button", { name: "Abandon workflow" }).click();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    expect(await callsTo(page, "abandon_workflow")).toHaveLength(1);
    // The abandoned workflow is still shown, but has nothing left to abandon.
    await page.keyboard.press("Control+k");
    await palette.getByRole("combobox").fill("abandon");
    await expect(palette.getByRole("option").first()).toContainText("No workflow running");
  });

  test("the text size can be changed from the palette, as from the View menu", async ({ page }) => {
    await openProject(page);
    await page.keyboard.press("Control+k");
    await page.getByRole("option", { name: /Larger text/ }).click();
    await page.keyboard.press("Control+,");
    const dialog = page.getByRole("dialog", { name: "Settings" });
    await dialog.getByRole("tab", { name: "Appearance" }).click();
    await expect(dialog.getByRole("group", { name: "Text size" }).locator("output")).toHaveText("17 px");
  });

  test("Ctrl+, while Settings is open keeps the tab being read", async ({ page }) => {
    await openProject(page);
    await page.keyboard.press("Control+,");
    const dialog = page.getByRole("dialog", { name: "Settings" });
    await dialog.getByRole("tab", { name: "Appearance" }).click();
    await page.keyboard.press("Control+,");
    await page.waitForTimeout(150);
    await expect(dialog.getByRole("tab", { name: "Appearance" })).toHaveAttribute("aria-selected", "true");
  });

  test("resume all and about report back in a toast", async ({ page }) => {
    await openProject(page);
    await page.keyboard.press("Control+k");
    await page.getByRole("option", { name: /Resume all agents/ }).click();
    await expect(page.getByText("Resumed 2 agents. 1 more waits because Codex is at the usage limit.")).toBeVisible();
    await page.keyboard.press("Control+k");
    await page.getByRole("option", { name: /About rlab/ }).click();
    await expect(page.getByText("Assay 0.2.0: a studio for running coding agents on AI research.")).toBeVisible();
    await snap(page, "toasts");
  });

  test("the decision log action opens its tab, and Ctrl+O opens a folder", async ({ page }) => {
    await openProject(page);
    await page.keyboard.press("Control+k");
    await page.getByRole("option", { name: /Open decision log/ }).click();
    await expect(page.getByRole("tab", { name: "Decision log" })).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Control+o");
    await expect.poll(async () => (await callsTo(page, "open_folder")).length).toBe(1);
  });
});

test.describe("resume banner", () => {
  test("names what was cut off and resumes one agent or all of them", async ({ page }) => {
    await page.goto("/?create=interrupted");
    const banner = page.getByRole("region", { name: "Interrupted agents" });
    await expect(banner).toContainText("3 agents were working when Assay closed.");
    await banner.getByRole("button", { name: "Choose…" }).click();
    await expect(banner.getByRole("listitem")).toHaveCount(3);
    await snap(page, "resume-banner");
    await banner.getByRole("listitem").filter({ hasText: "The lead" }).getByRole("button", { name: "Resume" }).click();
    await expect(banner.getByRole("listitem")).toHaveCount(2);
    expect((await callsTo(page, "resume_interrupted")).at(-1)?.args).toEqual({ cardIds: ["lead"] });
    await banner.getByRole("button", { name: "Resume all" }).click();
    await expect(banner).toHaveCount(0);
  });

  test("dismiss forgets the interrupted work", async ({ page }) => {
    await page.goto("/?create=interrupted");
    await page.getByRole("region", { name: "Interrupted agents" }).getByRole("button", { name: "Dismiss" }).click();
    await expect(page.getByRole("region", { name: "Interrupted agents" })).toHaveCount(0);
    expect(await callsTo(page, "dismiss_interrupted")).toHaveLength(1);
  });
});

test.describe("plan review", () => {
  test("shows the summary, graph and steps with their dependencies", async ({ page }) => {
    await page.goto(REVIEW);
    await expect(page.getByRole("heading", { name: "Reproduce LPL on STL-10" })).toBeVisible();
    await expect(page.getByText("3 major steps · 6 substeps · 2 start right away")).toBeVisible();
    await expect(page.getByText("After Smoke run and VRAM/time budget")).toBeVisible();
    await expect(page.getByText("Will ask you: Train for the paper's 800 epochs, or 200 to fit the GPU budget?")).toBeVisible();
    await snap(page, "plan-review");
  });

  test("selected steps share one note sent to the planner", async ({ page }) => {
    await page.goto(REVIEW);
    await page.getByRole("checkbox", { name: "Data and model (whole step)" }).click();
    const note = page.getByRole("textbox", { name: "Your suggestion for the selected steps" });
    await expect(note).toBeFocused();
    await page.locator("main").getByRole("button", { name: "Full ConvNet reproduction" }).click();
    await expect(page.getByRole("checkbox", { name: "Full ConvNet reproduction" })).toHaveAttribute("aria-checked", "true");
    await expect(page.getByRole("heading", { name: "Shared note on 2 steps" })).toBeVisible();
    await note.fill("Run these on the cluster's A100s instead of this laptop.");
    await snap(page, "plan-note");
    await note.press("Control+Enter");
    await expect(page.getByText("Sent to the planner.", { exact: false })).toBeVisible();
    await expect(page.getByRole("heading", { name: /note on/i })).toHaveCount(0);
    expect((await callsTo(page, "send_plan_note")).at(-1)?.args).toEqual({
      plannerId: "f0014-reproduce-lpl-on-stl-10",
      steps: [
        { level: "major", id: "setup" },
        { level: "substep", id: "full" },
      ],
      note: "Run these on the cluster's A100s instead of this laptop.",
    });
  });

  test("Escape in the note clears the selection but keeps the note; a chip removes one step", async ({ page }) => {
    await page.goto(REVIEW);
    await page.getByRole("checkbox", { name: "LPL ConvNet implementation" }).click();
    await page.getByRole("checkbox", { name: "Choose the training budget" }).click();
    await page.getByRole("list", { name: "Selected steps" }).getByRole("button", { name: "Remove LPL ConvNet implementation" }).click();
    await expect(page.getByRole("heading", { name: "Note on 1 step" })).toBeVisible();
    const note = page.getByRole("textbox", { name: "Your suggestion for the selected steps" });
    await note.fill("Use 200 epochs.");
    await note.press("Escape");
    await expect(page.getByRole("heading", { name: /note on/i })).toHaveCount(0);
    await page.getByRole("checkbox", { name: "Choose the training budget" }).click();
    await expect(note).toHaveValue("Use 200 epochs.");
  });

  test("approving asks first and names the reviewed revision", async ({ page }) => {
    await page.goto(REVIEW);
    await page.getByRole("button", { name: "Approve workflow & start" }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("2 substeps start right away");
    await snap(page, "confirm-approve");
    await confirm.getByRole("button", { name: "Approve & start" }).click();
    await expect(confirm).toHaveCount(0);
    expect((await callsTo(page, "approve_plan")).at(-1)?.args).toEqual({ plannerId: "f0014-reproduce-lpl-on-stl-10", revision: "rev-3" });
  });

  test("discarding asks first, and the review is gone", async ({ page }) => {
    await page.goto(REVIEW);
    await page.getByRole("button", { name: "Discard plan" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Discard plan" }).click();
    await expect(page.getByRole("button", { name: "Approve workflow & start" })).toHaveCount(0);
    expect(await callsTo(page, "discard_plan")).toHaveLength(1);
  });

  test("before a proposal arrives it says the planner is reading", async ({ page }) => {
    await page.goto(`${REVIEW}?plan=planning`);
    await expect(page.getByRole("heading", { name: "Planning" })).toBeVisible();
    await snap(page, "plan-planning");
  });

  test("a planner waiting for the researcher puts the cursor in the chat, even when it is already open", async ({ page }) => {
    await page.goto(`${REVIEW}?plan=waiting`);
    await expect(page.getByRole("heading", { name: "The planner is waiting for you" })).toBeVisible();
    await page.getByRole("button", { name: "Reply in the chat" }).click();
    await expect(page.getByRole("textbox", { name: /^Message the/ })).toBeFocused();
  });

  test("a planner that stopped before proposing says so and starts again", async ({ page }) => {
    await page.goto(`${REVIEW}?plan=stopped`);
    await expect(page.getByRole("heading", { name: "The planner stopped before proposing a plan" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Planning" })).toHaveCount(0);
    await snap(page, "plan-stopped");
    await page.getByRole("button", { name: "Start the planner again" }).click();
    await expect(page.getByRole("heading", { name: "Planning" })).toBeVisible();
    expect(await callsTo(page, "restart_planner")).toHaveLength(1);
  });

  test("while the planner revises, the review says so and approving asks about it", async ({ page }) => {
    await page.goto(`${REVIEW}?plan=revising`);
    await expect(page.getByRole("status").filter({ hasText: "The planner is revising the plan" })).toBeVisible();
    await page.getByRole("button", { name: "Approve workflow & start" }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("The planner is still revising this plan.");
    await snap(page, "confirm-approve-revising");
    await confirm.getByRole("button", { name: "Cancel" }).click();
    expect(await callsTo(page, "approve_plan")).toHaveLength(0);
  });
});

test.describe("changing the workflow", () => {
  const CHANGE = `${REVIEW}?plan=revision&board=revising`;

  test("the board's Change the workflow asks what should change and starts the planner", async ({ page }) => {
    await openProject(page);
    await page.getByRole("button", { name: "Change the workflow" }).click();
    const dialog = page.getByRole("dialog", { name: "Change the workflow" });
    await expect(dialog).toContainText("stay on hold until you approve or discard the change");
    await expect(dialog.getByRole("button", { name: "Draft the change" })).toBeDisabled();
    const request = dialog.getByRole("textbox", { name: "What should change" });
    await request.fill("Rewrite every finished code substep as Jupyter notebooks; keep the cluster runs as they are.");
    await snap(page, "revision-request");
    await request.press("Control+Enter");
    await expect(dialog).toHaveCount(0);
    await expect(page.getByText("The planner is drafting the change.")).toBeVisible();
    expect((await callsTo(page, "start_revision")).at(-1)?.args).toEqual({ request: "Rewrite every finished code substep as Jupyter notebooks; keep the cluster runs as they are." });
  });

  test("Ctrl+K offers the change, and while one is drafted it opens its review instead", async ({ page }) => {
    await openProject(page, "?create=revising&board=revising&plan=revision");
    const banner = page.getByRole("region", { name: "Change being drafted" });
    await expect(banner).toContainText("A change to this workflow is being drafted");
    await expect(page.getByRole("button", { name: "Change the workflow" })).toHaveCount(0);
    await snap(page, "revision-board");
    await page.keyboard.press("Control+k");
    const palette = page.getByRole("dialog", { name: "Command palette" });
    await palette.getByRole("combobox").fill("change the workflow");
    await expect(palette.getByRole("option").first()).toContainText("Change the workflow");
    await palette.getByRole("combobox").press("Enter");
    await expect(page.getByRole("dialog", { name: "Change the workflow" })).toHaveCount(0);
    await expect(page.getByText("Proposed change · revision 1 → 2")).toBeVisible();
  });

  test("the review marks every substep with what the change does and why", async ({ page }) => {
    await page.goto(CHANGE);
    await expect(page.getByText("Proposed change · revision 1 → 2")).toBeVisible();
    await expect(page.getByText("2 redone · 1 replaced · 1 new · 2 out of date · 1 unchanged")).toBeVisible();
    const data = page.locator('[data-change="redo"]').filter({ hasText: "STL-10 data pipeline" });
    await expect(data).toContainText("Move the pipeline into notebooks/01_data.ipynb");
    await expect(data).toContainText("Now: Done");
    await expect(page.locator('[data-change="out-of-date"]')).toHaveCount(2);
    // A kept substep that stops waiting for redone work says so.
    const budget = page.locator('[data-change="unchanged"]').filter({ hasText: "Choose the training budget" });
    await expect(budget).toContainText("No longer waits for “LPL ConvNet implementation”");
    await budget.screenshot({ path: shot("revision-rewired") });
    const taken = page.getByRole("region", { name: "Taken out of the workflow" });
    await expect(taken).toContainText("Replaced by");
    await expect(taken.getByRole("checkbox")).toHaveCount(1);
    await expect(page.getByRole("region", { name: "Rule changes" })).toContainText("AGENTS.md");
    await expect(page.getByRole("region", { name: "Time left" })).toContainText("Adds about 3 h 25 min");
    await expect(page.getByRole("region", { name: "Time left" })).toContainText("18.5 slice-hours");
    await expect(page.getByRole("note").filter({ hasText: "on hold while you review" })).toBeVisible();
    await snap(page, "revision-review");
    await page.emulateMedia({ colorScheme: "light" });
    await page.evaluate(() => (document.documentElement.dataset.theme = "light"));
    await snap(page, "revision-review-light");
  });

  test("approving asks first and names the reviewed draft", async ({ page }) => {
    await page.goto(CHANGE);
    await page.getByRole("button", { name: "Approve revision" }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("Approve revision 2 of the workflow?");
    await expect(confirm).toContainText("2 substeps go back to work with the planner's note");
    await expect(confirm).toContainText("Runs still going keep going unless you cancel them.");
    await snap(page, "revision-confirm-approve");
    await confirm.getByRole("button", { name: "Approve revision" }).click();
    await expect(confirm).toHaveCount(0);
    expect((await callsTo(page, "approve_revision")).at(-1)?.args).toEqual({ plannerId: "f0014-reproduce-lpl-on-stl-10", draft: "rev-r2-1" });
  });

  test("discarding asks first and keeps the workflow as it is", async ({ page }) => {
    await page.goto(CHANGE);
    await page.getByRole("button", { name: "Discard change" }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("stays as it is at revision 1");
    await snap(page, "revision-confirm-discard");
    await confirm.getByRole("button", { name: "Discard change" }).click();
    await expect(page.getByRole("button", { name: "Approve revision" })).toHaveCount(0);
    expect(await callsTo(page, "discard_plan")).toHaveLength(1);
  });

  test("a note on substeps of the change goes to its planner", async ({ page }) => {
    await page.goto(CHANGE);
    await page.locator("main").getByRole("checkbox", { name: "Probe analysis notebook" }).click();
    await page.getByRole("region", { name: "Taken out of the workflow" }).getByRole("checkbox", { name: "Layer-wise linear probe analysis" }).click();
    await expect(page.getByRole("list", { name: "Selected steps" }).getByRole("listitem")).toHaveCount(2);
    const note = page.getByRole("textbox", { name: "Your suggestion for the selected steps" });
    await note.fill("Keep the per-layer CSV next to the notebook.");
    await snap(page, "revision-note");
    await note.press("Control+Enter");
    await expect(page.getByRole("heading", { name: /note on/i })).toHaveCount(0);
    expect((await callsTo(page, "send_plan_note")).at(-1)?.args).toEqual({
      plannerId: "f0014-reproduce-lpl-on-stl-10",
      steps: [
        { level: "substep", id: "probe-notebook" },
        { level: "substep", id: "probe" },
      ],
      note: "Keep the per-layer CSV next to the notebook.",
    });
  });

  test("a run the change makes obsolete can be cancelled, after asking", async ({ page }) => {
    await page.goto(CHANGE);
    const obsolete = page.getByRole("region", { name: "Running work this change makes obsolete" });
    await expect(obsolete).toContainText("Full ConvNet reproduction");
    await obsolete.getByRole("button", { name: "Cancel" }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("Cancel run r2 of “Full ConvNet reproduction”?");
    await snap(page, "revision-cancel-run");
    await confirm.getByRole("button", { name: "Cancel the run" }).click();
    await expect(page.getByText("Cancelled run r2.")).toBeVisible();
    expect((await callsTo(page, "cancel_obsolete_run")).at(-1)?.args).toEqual({ cardId: "r0011-full-convnet-reproduction", run: "r2" });
    await expect(obsolete.getByRole("button", { name: "Cancel" })).toHaveCount(0);
  });

  test("before the change is drafted the review says the planner is drafting it", async ({ page }) => {
    await page.goto(`${REVIEW}?plan=revision-drafting&board=revising`);
    await expect(page.getByRole("heading", { name: "Drafting the change" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Discard this change" })).toBeVisible();
    await snap(page, "revision-drafting");
  });

  test("a change that no longer fits the workflow cannot be approved", async ({ page }) => {
    await page.goto(`${REVIEW}?plan=revision-problem&board=revising`);
    await expect(page.getByRole("alert").filter({ hasText: "no longer fits the workflow" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Approve revision" })).toBeDisabled();
    await snap(page, "revision-problem");
  });

  test("runs from before a substep was redone are marked on the Runs tab", async ({ page }) => {
    await page.goto("/?runs=revised");
    await page.getByRole("tab", { name: "Runs" }).click();
    const older = page.getByRole("article", { name: "Run r3" });
    await expect(older).toContainText("Revision 1");
    await expect(older.getByRole("note")).toContainText("redone in revision 2, so these results no longer count");
    await expect(page.getByRole("article", { name: "Run r4" })).toContainText("Revision 2");
    await page.getByRole("article", { name: "Run r4" }).getByRole("button", { expanded: true }).click();
    await older.scrollIntoViewIfNeeded();
    await snap(page, "revision-runs");
  });
});
