import { expect, test } from "@playwright/test";

test("Findings shows each hypothesis with its experiments, and opens those that need a look", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Findings" }).click();

  await expect(page.getByRole("heading", { name: "Findings" })).toBeVisible();
  const c4 = page.getByRole("region", { name: "Hypothesis C4" });
  await expect(c4.getByRole("button", { name: /C4 · Decorr\. off/ })).toHaveAttribute("aria-expanded", "true");
  await expect(c4.getByText("Review 002 passed")).toBeVisible();
  await expect(c4.getByText("3 configurations, 9 runs (2 failed)")).toBeVisible();
  await expect(c4.getByText("claude: supported")).toBeVisible();
  await expect(c4.getByRole("row", { name: /top_layer_acc/ })).toContainText("! 0.580");

  // A hypothesis no experiment tests stays closed; one whose plan review failed opens.
  await expect(page.getByRole("region", { name: "Hypothesis C6" }).getByRole("button", { name: /C6/ })).toHaveAttribute("aria-expanded", "false");
  const c7 = page.getByRole("region", { name: "Hypothesis C7" });
  await expect(c7.getByRole("alert")).toContainText("Plan review 001 failed, so the full run is held");

  // A claim that names no hypothesis is still shown, under its experiment.
  await expect(page.getByRole("row", { name: /pr_block8/ })).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots/findings.png", animations: "disabled" });
});

test("the researcher signs a claim off after seeing what was checked, and can withdraw it", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Findings" }).click();
  const row = page.getByRole("row", { name: /top_layer_acc/ });
  await row.getByRole("button", { name: "Sign off…" }).click();

  const dialog = page.getByRole("dialog", { name: "Sign off top_layer_acc" });
  await expect(dialog.getByText("Recomputed from r4's own metrics")).toBeVisible();
  await expect(dialog.getByText("Tried 3 configurations, 9 runs (2 failed)")).toBeVisible();
  await expect(dialog.getByText("The second analyst got 0.580")).toBeVisible();
  await dialog.getByRole("textbox").fill("Looked at the per-seed curves.");
  await page.screenshot({ path: "e2e/screenshots/findings-sign-off.png", animations: "disabled" });
  await dialog.getByRole("button", { name: "Sign off" }).click();

  await expect(dialog).toBeHidden();
  await expect(page.locator("p[role=status]")).toContainText("Signed off top_layer_acc.");
  await expect(row).toContainText("Signed off");
  await row.hover();
  await row.getByRole("button", { name: "Withdraw" }).click();
  await expect(row.getByRole("button", { name: "Sign off…" })).toBeVisible();
});

test("asking a second analyst shows it working, then its result", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Findings" }).click();
  const c4 = page.getByRole("region", { name: "Hypothesis C4" });
  await c4.getByRole("button", { name: "Ask the second analyst again" }).click();
  await expect(c4.getByText("Analysing…")).toBeVisible();
  await expect(c4.getByText("agrees on 1 of 2 claims")).toBeVisible({ timeout: 5000 });
});

test("exporting claims says where they went and how many are unsigned", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Findings" }).click();
  await page.getByRole("button", { name: "Export claims for LaTeX" }).click();
  await expect(page.locator("p[role=status]")).toContainText("research/claims.tex");
  await expect(page.locator("p[role=status]")).toContainText("not signed off yet");
});
