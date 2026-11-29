import { expect, test, type Page } from "@playwright/test";

async function snap(page: Page, name: string) {
  await page.screenshot({ path: `e2e/screenshots/${name}.png`, animations: "disabled" });
}

const badge = (page: Page, name: string) => page.getByRole("button", { name: new RegExp(`^${name}\\. Show what changed`) });

test("no badge when Assay is up to date", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Settings" })).toBeVisible();
  await expect(page.getByRole("button", { name: /Show what changed/ })).toHaveCount(0);
});

test("a found update shows a badge with notes and installs on click", async ({ page }) => {
  await page.goto("/?updates=available");
  await badge(page, "Update to 0.4.0").click();
  const popover = page.getByRole("dialog");
  await expect(popover.getByRole("heading", { name: "Assay 0.4.0" })).toBeVisible();
  await expect(popover.getByText("you have 0.3.0")).toBeVisible();
  await expect(popover.getByText("Failed checks now say what the checker found.")).toBeVisible();
  await snap(page, "update-available");

  await popover.getByRole("button", { name: "Install now" }).click();
  await expect(popover.getByText("Assay 0.4.0 is installed. Restart Assay to use it.")).toBeVisible();
  await expect(badge(page, "Restart to update")).toBeVisible();
  await expect(popover.getByRole("button", { name: "Restart rlab" })).toBeEnabled();

  await page.keyboard.press("Escape");
  await expect(popover).toBeHidden();
});

test("the update popover reads well in the light theme", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("rlab.theme", "light"));
  await page.goto("/?updates=package");
  await badge(page, "Update to 0.4.0").click();
  await expect(page.getByRole("button", { name: "Install (asks for your password)" })).toBeVisible();
  await snap(page, "update-package-light");
});

test("a downloaded update says it waits for working agents", async ({ page }) => {
  await page.goto("/?updates=waiting");
  await badge(page, "Update to 0.4.0").click();
  await expect(page.getByText("Installs when the 2 working agents finish, or when you quit.")).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Install now" })).toBeDisabled();
  await snap(page, "update-waiting");
});

test("a download in progress shows its progress", async ({ page }) => {
  await page.goto("/?updates=downloading");
  await badge(page, "Update to 0.4.0").click();
  await expect(page.getByText("Downloading… 62%")).toBeVisible();
  await expect(page.getByRole("button", { name: /Install/ })).toHaveCount(0);
  await snap(page, "update-downloading");
});

test("a package install asks first and falls back to a command to paste", async ({ page }) => {
  await page.goto("/?updates=package");
  await badge(page, "Update to 0.4.0").click();
  const popover = page.getByRole("dialog");
  await expect(popover.getByText("Installing asks for your password, so it waits for you.")).toBeVisible();
  await snap(page, "update-package");

  await popover.getByRole("button", { name: "Install (asks for your password)" }).click();
  await expect(popover.getByText(/The password prompt was closed or refused/)).toBeVisible();
  await expect(popover.getByText(/^sudo apt install .*rlab_0\.4\.0_amd64\.deb$/)).toBeVisible();
  await popover.getByRole("button", { name: "Copy the install command" }).click();
  await expect(popover.getByText("Copied")).toBeVisible();
  await snap(page, "update-manual");
});

test("restart waits while an agent works", async ({ page }) => {
  await page.goto("/?updates=installed");
  await badge(page, "Restart to update").click();
  const restart = page.getByRole("button", { name: "Restart rlab" });
  await expect(restart).toBeDisabled();
  await expect(page.getByText("An agent is working. Restart once it finishes; the update is already installed.")).toBeVisible();
  await snap(page, "update-installed");
});

test("after an update the badge says so until dismissed", async ({ page }) => {
  await page.goto("/?updates=updated");
  await badge(page, "Updated to 0.3.0").click();
  await expect(page.getByText("Assay was updated to 0.3.0")).toBeVisible();
  await snap(page, "update-updated");
  await page.getByRole("button", { name: "Dismiss" }).click();
  await expect(page.getByRole("button", { name: /Show what changed/ })).toHaveCount(0);
});

test("a portable copy only links to the download page", async ({ page }) => {
  await page.goto("/?updates=portable");
  await badge(page, "Update to 0.4.0").click();
  await expect(page.getByRole("button", { name: "Open the download page" })).toBeVisible();
  await expect(page.getByText("Windows, from the .zip")).toBeVisible();
});

test("settings show the switches, save them and check now", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("tab", { name: "Updates" }).click();
  await expect(dialog.getByText("Assay 0.3.0 is the newest version · checked 4 min ago")).toBeVisible();
  await expect(dialog.getByText("Linux AppImage")).toBeVisible();
  const check = dialog.getByRole("switch", { name: "Check for updates" });
  const automatic = dialog.getByRole("switch", { name: "Install updates automatically" });
  await expect(check).toBeChecked();
  await expect(automatic).toBeChecked();
  await snap(page, "update-settings");

  await automatic.click();
  await expect(automatic).not.toBeChecked();
  await expect(check).toBeChecked();

  await dialog.getByRole("button", { name: "Check now" }).click();
  await expect(dialog.getByText("Assay 0.3.0 is the newest version · checked just now")).toBeVisible();
});

test("the badge opens update settings, which show the new version", async ({ page }) => {
  await page.goto("/?updates=available");
  await badge(page, "Update to 0.4.0").click();
  await page.getByRole("button", { name: "Update settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await expect(dialog.getByRole("tab", { name: "Updates", selected: true })).toBeVisible();
  await expect(dialog.getByRole("heading", { name: "Assay 0.4.0" })).toBeVisible();
  await snap(page, "update-settings-available");
});

test("a failed check says why in settings", async ({ page }) => {
  await page.goto("/?updates=failed");
  await page.getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("tab", { name: "Updates" }).click();
  await expect(dialog.getByText("Assay could not reach the update server: connection timed out.")).toBeVisible();
  await snap(page, "update-failed");
});
