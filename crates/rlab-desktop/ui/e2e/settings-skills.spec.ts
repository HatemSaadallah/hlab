import { expect, test, type Page } from "@playwright/test";

async function openSkills(page: Page, scenario: Record<string, boolean> = {}) {
  await page.addInitScript((value) => {
    (window as { __settingsScenario?: Record<string, boolean> }).__settingsScenario = value;
  }, scenario);
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("tab", { name: "Skills" }).click();
  await expect(dialog.getByRole("heading", { name: "How agents get skills" })).toBeVisible();
  return dialog;
}

async function snap(page: Page, name: string) {
  await page.screenshot({ path: `e2e/screenshots/${name}.png`, animations: "disabled" });
}

test("skills tab shows the defaults per role, why some stay off, and saves a change", async ({ page }) => {
  const dialog = await openSkills(page);
  const superpowers = dialog.getByRole("region", { name: "Superpowers skills" });

  await expect(dialog.getByText("This project has not chosen skills yet")).toBeVisible();
  await expect(superpowers.getByText("7.0.2")).toBeVisible();
  await expect(superpowers.getByRole("switch", { name: "Test-driven development for Substeps" })).toBeChecked();
  await expect(superpowers.getByRole("switch", { name: "Brainstorming for Planner" })).toBeChecked();
  await expect(superpowers.getByRole("switch", { name: "Systematic debugging for Lead" })).toBeChecked();
  await expect(superpowers.getByRole("switch", { name: "Test-driven development for Checker" })).not.toBeChecked();
  await expect(superpowers.getByRole("switch", { name: "Using superpowers for Substeps" })).not.toBeChecked();
  await expect(superpowers.getByText("Off by default: It tells agents to invoke skills before any reply")).toBeVisible();
  await expect(dialog.getByText("AGY cannot hide them for one role.")).toBeVisible();
  await expect(dialog.getByText("Runs without skills: `codex exec`")).toBeVisible();
  await snap(page, "settings-skills");

  // Give the checker one skill: the tab shows unsaved edits until saved.
  await superpowers.getByRole("switch", { name: "Verification before completion for Checker" }).click();
  await expect(dialog.getByText("Unsaved changes")).toBeVisible();
  await expect(dialog.getByRole("tab", { name: "Skills" }).getByTitle("Unsaved changes")).toBeVisible();
  await dialog.locator(".overflow-y-auto").evaluate((el) => (el.scrollTop = 900));
  await snap(page, "settings-skills-unsaved");

  await dialog.getByRole("button", { name: "Save skills" }).click();
  await expect(dialog.getByText("Saved. New agent sessions get these skills.")).toBeVisible();
  await expect(dialog.getByText("This project has not chosen skills yet")).toBeHidden();
  await expect(superpowers.getByRole("switch", { name: "Verification before completion for Checker" })).toBeChecked();
});

test("unsaved skill edits survive saving another tab", async ({ page }) => {
  const dialog = await openSkills(page);
  const project = dialog.getByRole("region", { name: "This project skills" });
  await project.getByRole("switch", { name: "Project rules for Checker" }).click();

  await dialog.getByRole("tab", { name: "Project" }).click();
  await dialog.getByRole("textbox", { name: "Display name" }).fill("Grid cell replays");
  await dialog.getByRole("button", { name: "Save name" }).click();
  await expect(dialog.getByText("Saved the project name. The folder keeps its name.")).toBeVisible();

  await dialog.getByRole("tab", { name: "Skills" }).click();
  await expect(project.getByRole("switch", { name: "Project rules for Checker" })).toBeChecked();
  await expect(dialog.getByText("Unsaved changes")).toBeVisible();
});

test("without superpowers the tab offers to install it, then shows its skills", async ({ page }) => {
  const dialog = await openSkills(page, { noSuperpowers: true });
  const superpowers = dialog.getByRole("region", { name: "Superpowers skills" });
  await expect(superpowers.getByText("Not installed", { exact: true })).toBeVisible();
  await expect(superpowers.getByText("claude plugin install superpowers@claude-plugins-official")).toBeVisible();
  await snap(page, "settings-skills-not-installed");

  await superpowers.getByRole("button", { name: "Install superpowers" }).click();
  await expect(dialog.getByText("Installed superpowers. Its skills are listed below.")).toBeVisible();
  await expect(superpowers.getByRole("switch", { name: "Test-driven development for Substeps" })).toBeChecked();
});

test("an unreadable skill choice blocks saving and says why", async ({ page }) => {
  const dialog = await openSkills(page, { skillsLocked: true });
  await expect(dialog.getByText("Saving is off, so the project's skill choice is not replaced.")).toBeVisible();
  await expect(dialog.getByRole("switch", { name: "Brainstorming for Planner" })).toBeDisabled();
  await expect(dialog.getByRole("button", { name: "Save skills" })).toBeDisabled();
});

test("the skills tab reads well in the light theme", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.addInitScript(() => localStorage.setItem("rlab.theme", "light"));
  await openSkills(page);
  await snap(page, "settings-skills-light");
});
