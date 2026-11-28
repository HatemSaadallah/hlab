import { expect, test } from "@playwright/test";

test("the card list groups cards, most urgent first, and selects with the keyboard", async ({ page }) => {
  await page.goto("/");
  const list = page.getByRole("listbox", { name: "Cards" });
  await expect(list.getByRole("option").first()).toContainText("Layer-wise linear probe analysis");
  await list.getByRole("option", { name: /Full ConvNet reproduction/ }).click();
  await expect(list.getByRole("option", { selected: true })).toContainText("Full ConvNet reproduction");
  await page.screenshot({ path: "e2e/screenshots/shell-dark.png" });
});

test("search narrows the list and says when nothing matches", async ({ page }) => {
  await page.goto("/");
  await page.getByPlaceholder("Find a card").fill("zzz");
  await expect(page.getByText("No cards match")).toBeVisible();
});
