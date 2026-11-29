import { expect, test, type Locator, type Page } from "@playwright/test";

// The status bar and its popovers against the fake data in mocks/areas/status.ts.
// `?status=<scenario>` picks the situation.

const shots = "e2e/screenshots";

function footer(page: Page): Locator {
  return page.getByLabel("Status bar");
}

function chip(page: Page, name: string): Locator {
  return footer(page).getByRole("button", { name: new RegExp(`^${name}:`) });
}

/** The bottom of the window, where the footer and its popovers are. */
async function shootBottom(page: Page, file: string, height = 560) {
  const viewport = page.viewportSize()!;
  await page.screenshot({
    path: `${shots}/${file}`,
    clip: { x: 0, y: viewport.height - height, width: viewport.width, height },
    animations: "disabled",
  });
}

/** The popover sits above its chip and inside the window. */
async function expectPlacedAbove(page: Page, trigger: Locator, popover: Locator) {
  const chipBox = (await trigger.boundingBox())!;
  const box = (await popover.boundingBox())!;
  const viewport = page.viewportSize()!;
  expect(box.y + box.height).toBeLessThanOrEqual(chipBox.y);
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
  expect(box.y).toBeGreaterThanOrEqual(0);
}

test("the footer shows the ETA, what does the work, the lead, the checker and usage", async ({ page }) => {
  await page.goto("/");
  await expect(chip(page, "ETA")).toContainText("≥ 3 h 20 min left");
  await expect(chip(page, "Work")).toContainText("Claude · opus");
  await expect(chip(page, "Lead")).toContainText("Codex · gpt-6.1-sol");
  await expect(chip(page, "Checker")).toContainText("Codex · gpt-6.1-sol");
  await expect(footer(page).getByRole("img", { name: /Claude usage limits: 42% of the 5-hour window/ })).toBeVisible();
  await page.screenshot({ path: `${shots}/status-window.png`, animations: "disabled" });
  await shootBottom(page, "status-footer.png", 120);
});

test("the ETA popover explains what it assumes and lists each substep; Escape closes it", async ({ page }) => {
  await page.goto("/");
  await chip(page, "ETA").click();
  const popover = page.getByRole("dialog");
  await expect(popover.getByText("About 3 h 20 min left")).toBeVisible();
  await expect(popover.getByRole("list", { name: "What the ETA assumes" })).toContainText("up to 2 at once");
  const rows = popover.getByRole("list", { name: "Unfinished substeps" }).getByRole("listitem");
  await expect(rows).toHaveCount(12);
  await expect(rows.first()).toContainText("agent: waiting on the first epoch");
  await expectPlacedAbove(page, chip(page, "ETA"), popover);
  await shootBottom(page, "status-eta.png", 720);
  await popover.getByRole("button", { name: "Show 2 more" }).click();
  await expect(rows).toHaveCount(14);
  await page.keyboard.press("Escape");
  await expect(popover).toBeHidden();
  await expect(chip(page, "ETA")).toBeFocused();
});

test("an ETA that waits on the researcher or overran is highlighted", async ({ page }) => {
  await page.goto("/?status=attention");
  await expect(chip(page, "ETA")).toHaveClass(/bg-warning/);
  await chip(page, "ETA").click();
  await expect(page.getByRole("dialog")).toContainText("Past its estimate · agent: waiting on the first epoch");
  await expect(page.getByRole("dialog")).toContainText("1 substep is waiting on you");
  await shootBottom(page, "status-attention.png", 720);
});

test("the ETA says plainly when everything is done or it cannot be worked out", async ({ page }) => {
  await page.goto("/?status=done");
  await expect(chip(page, "ETA")).toContainText("all substeps done");
  await chip(page, "ETA").click();
  await expect(page.getByRole("dialog")).toContainText("Every substep is done");
  await shootBottom(page, "status-eta-done.png", 360);

  await page.goto("/?status=unavailable");
  await chip(page, "ETA").click();
  await expect(page.getByRole("dialog")).toContainText("The ETA could not be worked out");
  await shootBottom(page, "status-eta-unavailable.png", 360);
});

test("there is no ETA chip without an approved workflow", async ({ page }) => {
  await page.goto("/?status=no-workflow");
  await expect(chip(page, "Work")).toBeVisible();
  await expect(chip(page, "ETA")).toHaveCount(0);
});

test("a work model preset applies at once and the footer follows", async ({ page }) => {
  await page.goto("/");
  await chip(page, "Work").click();
  const popover = page.getByRole("dialog");
  await expect(popover.getByText("Selected: Smoke run and VRAM/time budget")).toBeVisible();
  await expect(popover.getByRole("radio", { name: "Opus", checked: true })).toBeVisible();
  await shootBottom(page, "status-work.png", 820);
  await popover.getByRole("radio", { name: "Sonnet" }).click();
  await expect(popover.getByText("Saved.")).toBeVisible();
  await expect(chip(page, "Work")).toContainText("Claude · sonnet");
});

test("a typed model id applies with Enter", async ({ page }) => {
  await page.goto("/");
  await chip(page, "Work").click();
  const field = page.getByRole("dialog").getByPlaceholder("Another model id");
  await field.fill("claude-opus-5-5");
  await field.press("Enter");
  await expect(chip(page, "Work")).toContainText("Claude · claude-opus-5-5");
  await expect(field).toHaveValue("claude-opus-5-5");
});

test("the project default and the substep's own backend are separate choices", async ({ page }) => {
  await page.goto("/");
  await chip(page, "Work").click();
  const popover = page.getByRole("dialog");
  await popover.getByRole("group", { name: "Backend for this substep" }).getByRole("radio", { name: "AGY" }).click();
  await expect(popover.getByText("Switches to AGY when this turn ends")).toBeVisible();
  await expect(popover.getByText("AGY has no effort setting.")).toBeVisible();
  await expect(chip(page, "Work")).toContainText("AGY");
  const projectDefault = popover.getByRole("group", { name: "Project default backend" });
  await expect(projectDefault.getByRole("radio", { name: "Claude", checked: true })).toBeVisible();
});

test("the lead keeps its own model apart from the work model", async ({ page }) => {
  await page.goto("/");
  await chip(page, "Lead").click();
  const popover = page.getByRole("dialog");
  await expect(popover.getByText(/“Same as work” is account default on Codex/)).toBeVisible();
  await shootBottom(page, "status-lead.png", 480);
  await popover.getByRole("radio", { name: "Same as work" }).click();
  await expect(chip(page, "Lead")).toContainText("Codex · account default");
  await expect(chip(page, "Work")).toContainText("Claude · opus");
});

test("the checker warns about an unverified default and can be changed or turned off", async ({ page }) => {
  await page.goto("/");
  await chip(page, "Checker").click();
  const popover = page.getByRole("dialog");
  await expect(popover.getByRole("note")).toContainText("Assay cannot tell whether your ChatGPT sign-in accepts it");
  await shootBottom(page, "status-checker.png", 700);
  await popover.getByRole("group", { name: "Checker model presets" }).getByRole("radio", { name: "gpt-6.1-sol" }).click();
  await expect(popover.getByRole("note")).toHaveCount(0);
  await popover.getByRole("group", { name: "Checker backend" }).getByRole("radio", { name: "Claude" }).click();
  await expect(chip(page, "Checker")).toContainText("Claude · default model");
  await popover.getByRole("group", { name: "Independent checks" }).getByRole("radio", { name: "Off" }).click();
  await expect(chip(page, "Checker")).toContainText("Off");
  await expect(popover).toContainText("Substeps count as done without a second opinion.");
});

test("a usage-limit fallback offers the way back", async ({ page }) => {
  await page.goto("/?status=fallback");
  const back = footer(page).getByRole("button", { name: "Back to Claude" });
  await expect(footer(page)).toContainText("Running on Codex until Claude resets at 17:05");
  await expect(chip(page, "Work")).toContainText("Codex");
  await shootBottom(page, "status-fallback.png", 120);
  await back.click();
  await expect(back).toHaveCount(0);
  await expect(chip(page, "Work")).toContainText("Claude · opus");
});

test("unreadable settings are flagged and no popover can overwrite them", async ({ page }) => {
  await page.goto("/?status=broken");
  await expect(footer(page).getByRole("button", { name: /Settings unreadable/ })).toBeVisible();
  await chip(page, "Work").click();
  const popover = page.getByRole("dialog");
  await expect(popover.getByRole("alert")).toContainText("nothing here can be changed until the file is fixed");
  await expect(popover.getByRole("radio", { name: "Sonnet" })).toBeDisabled();
  await shootBottom(page, "status-broken.png", 820);
});

test("unreadable settings show no made-up backend or model for a stopped agent", async ({ page }) => {
  await page.goto("/?status=broken");
  await expect(chip(page, "Work")).toContainText("Unknown · settings unreadable");
  await expect(chip(page, "Work")).not.toContainText("default model");
});

test("skipping all prompts from the footer asks first, and Cancel keeps the mode", async ({ page }) => {
  await page.goto("/");
  await chip(page, "Work").click();
  const popover = page.getByRole("dialog");
  const permissions = popover.getByRole("group", { name: "Permissions" });
  await permissions.getByRole("radio", { name: /Skip all prompts/ }).click();
  const ask = popover.getByRole("alertdialog", { name: "Skip all prompts?" });
  await expect(ask).toContainText("without asking you");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(ask).toHaveCount(0);
  await expect(permissions.getByRole("radio", { name: /Accept edits/ })).toHaveAttribute("aria-checked", "true");

  await permissions.getByRole("radio", { name: /Skip all prompts/ }).click();
  await popover.getByRole("alertdialog").getByRole("button", { name: "Skip all prompts" }).click();
  await expect(permissions.getByRole("radio", { name: /Skip all prompts/ })).toHaveAttribute("aria-checked", "true");
  await expect(chip(page, "Work")).toContainText("skips all prompts");
});

test("without a project the footer says so instead of offering settings", async ({ page }) => {
  await page.goto("/?status=no-project");
  await expect(footer(page)).toContainText("No project open");
  await expect(chip(page, "Work")).toHaveCount(0);
});

test("with nothing selected the work chip counts running agents per backend", async ({ page }) => {
  await page.goto("/?status=idle");
  await expect(chip(page, "Work")).toContainText("2 on Claude · 1 on Codex");
});

test("popovers stay above their chip and inside a narrow window", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 700 });
  await page.goto("/");
  for (const name of ["ETA", "Work", "Lead", "Checker"]) {
    await chip(page, name).click();
    await expectPlacedAbove(page, chip(page, name), page.getByRole("dialog"));
    if (name === "Checker") await page.screenshot({ path: `${shots}/status-narrow.png`, animations: "disabled" });
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toBeHidden();
  }
});

test("the work popover reads well in the light theme", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/");
  await chip(page, "Work").click();
  await expect(page.getByRole("dialog").getByText("Permissions")).toBeVisible();
  await shootBottom(page, "status-work-light.png", 820);
});

test("a working agent's model can change now or after its turn", async ({ page }) => {
  await page.goto("/");
  await chip(page, "Work").click();
  const popover = page.getByRole("dialog");
  const when = popover.getByRole("group", { name: "When the selected substep's agent switches" });
  await expect(when.getByRole("radio", { name: "Now", checked: true })).toBeVisible();
  await expect(popover.getByText("uses the new model from its next step")).toBeVisible();
  await shootBottom(page, "status-work-switch-now.png", 900);
  await popover.getByRole("radio", { name: "Sonnet" }).click();
  await expect(popover.getByText("Saved.")).toBeVisible();
  await when.getByRole("radio", { name: "After this turn" }).click();
  await expect(popover.getByText("keeps its model until it finishes")).toBeVisible();
  await popover.getByRole("radio", { name: "Haiku" }).click();
  const switches = await page.evaluate(() => (window as unknown as { modelSwitches: { model: string; now: boolean }[] }).modelSwitches);
  expect(switches.map((s) => [s.model, s.now])).toEqual([
    ["sonnet", true],
    ["haiku", false],
  ]);
});
