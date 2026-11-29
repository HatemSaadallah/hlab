import { expect, test, type Page } from "@playwright/test";

async function openSettings(page: Page) {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await expect(dialog).toBeVisible();
  return dialog;
}

async function snap(page: Page, name: string) {
  await page.screenshot({ path: `e2e/screenshots/${name}.png`, animations: "disabled" });
}

test("agent tab shows settings, accounts, usage meters, inline validation and saves", async ({ page }) => {
  const dialog = await openSettings(page);

  // Wait for both settings and accounts (async CLI check) to load.
  await expect(dialog.getByRole("textbox", { name: "Claude Code" })).toHaveValue("opus");
  await expect(dialog.getByText("Neuro Lab · max_5x · claude.ai")).toBeVisible();
  await expect(dialog.getByRole("img", { name: "5-hour window: 42% used" })).toBeVisible();
  await expect(dialog.getByRole("img", { name: "7-day window: 81% used" })).toBeVisible();

  await snap(page, "settings-agent");
  await dialog.locator(".overflow-y-auto").evaluate((el) => (el.scrollTop = el.scrollHeight));
  await snap(page, "settings-agent-accounts");

  // Inline validation: switching to API billing without a helper command blocks save.
  await dialog.getByRole("radio", { name: "Anthropic API key" }).click();
  await expect(dialog.getByText("Set a personal API-key helper command before selecting API billing.")).toBeVisible();
  const saveButton = dialog.getByRole("button", { name: "Save agent settings" });
  await expect(saveButton).toBeDisabled();

  // Filling the helper command clears the error and lets the researcher save.
  await dialog.getByRole("textbox", { name: "API-key helper command" }).fill("pass show anthropic/api-key");
  await expect(saveButton).toBeEnabled();
  await saveButton.click();
  await expect(dialog.getByText("Saved. New agent sessions will use these settings.")).toBeVisible();

  // Account actions: confirm log out on Codex, then start log in and refresh.
  await dialog.getByRole("button", { name: "Log out" }).nth(1).click();
  const confirm = page.getByRole("alertdialog", { name: "Log out of Codex?" });
  await expect(confirm).toBeVisible();
  await confirm.getByRole("button", { name: "Log out" }).click();
  await expect(dialog.getByText("Logged out of Codex.")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Log in" })).toBeVisible();

  await dialog.getByRole("button", { name: "Log in" }).click();
  await expect(dialog.getByText("Codex sign-in started. Complete the browser flow, then click Refresh.")).toBeVisible();
  await dialog.getByRole("button", { name: "Refresh the Claude Code account" }).click();
  await expect(dialog.getByText("Refreshed the Claude Code account.")).toBeVisible();
});

test("saving one tab keeps unsaved edits in another, and closing asks first", async ({ page }) => {
  const dialog = await openSettings(page);
  await expect(dialog.getByRole("textbox", { name: "Claude Code" })).toHaveValue("opus");

  // Make an unsaved edit on the Agent tab.
  await dialog.getByRole("button", { name: "More agents at once" }).click();
  await expect(dialog.getByText("Unsaved changes")).toBeVisible();

  // Switch to Project, edit and save Display name.
  await dialog.getByRole("tab", { name: "Project" }).click();
  await dialog.getByRole("textbox", { name: "Display name" }).fill("Grid cell replays");
  await dialog.getByRole("button", { name: "Save name" }).click();
  await expect(dialog.getByText("Saved the project name. The folder keeps its name.")).toBeVisible();
  await expect(dialog.getByText("Grid cell replays")).toBeVisible();

  // Agent's unsaved edit survived the reload after saving Project name.
  await dialog.getByRole("tab", { name: "Agent" }).click();
  await expect(dialog.getByRole("group", { name: "Agents at once" }).locator("output")).toHaveText("3");

  // Escape asks before discarding unsaved edits.
  await page.keyboard.press("Escape");
  const confirm = page.getByRole("alertdialog", { name: "Discard unsaved changes?" });
  await expect(confirm).toBeVisible();
  await expect(confirm).toContainText("Agent");
  await snap(page, "settings-unsaved");

  await confirm.getByRole("button", { name: "Keep editing" }).click();
  await expect(confirm).toBeHidden();
  await expect(dialog).toBeVisible();

  await dialog.getByRole("button", { name: "Done" }).click();
  await expect(confirm).toBeVisible();
  await confirm.getByRole("button", { name: "Discard and close" }).click();
  await expect(dialog).toBeHidden();

  // Reopening with Ctrl+, drops discarded edits.
  await page.keyboard.press("Control+,");
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("group", { name: "Agents at once" }).locator("output")).toHaveText("2");
});

test("core checker tab toggles independent checks and saves the primary checker", async ({ page }) => {
  const dialog = await openSettings(page);
  await dialog.getByRole("tab", { name: "Core checker" }).click();
  await expect(dialog.getByRole("textbox", { name: "Model" })).toHaveValue("gpt-6.1-sol");

  await snap(page, "settings-checker");

  const plans = dialog.getByRole("switch", { name: "Review plans before full runs" });
  await expect(plans).toBeChecked();
  await plans.click();
  await expect(dialog.getByText("Full runs start without a plan review.")).toBeVisible();
  await expect(plans).not.toBeChecked();

  const toggle = dialog.getByRole("switch", { name: "Independent checks" });
  await expect(toggle).toBeChecked();
  await toggle.click();
  await expect(dialog.getByText("Independent checks are off. Substeps count as done without a check.")).toBeVisible();
  await expect(dialog.getByRole("switch", { name: "Review plans before full runs" })).toBeDisabled();

  await dialog.getByRole("radio", { name: "Claude Code" }).click();
  await dialog.getByRole("textbox", { name: "Model" }).fill("sonnet");
  await dialog.getByRole("button", { name: "Save core checker" }).click();
  await expect(dialog.getByText("Saved Claude Code as the core checker.")).toBeVisible();
});

test("claude mcp tab validates JSON, updates the session preview live, and saves", async ({ page }) => {
  const dialog = await openSettings(page);
  await dialog.getByRole("tab", { name: "Claude MCP" }).click();
  const editor = dialog.getByRole("textbox", { name: "MCP servers as JSON" });
  await expect(editor).toBeVisible();
  await expect(dialog.locator("pre")).toContainText('"RLAB_CARD": "r0010-smoke-run-and-vram-time"');

  await snap(page, "settings-mcp");

  // Reserved server name triggers inline validation and blocks Save.
  await editor.fill('{"rlab": {"command": "echo"}}');
  await expect(dialog.getByRole("alert")).toContainText("reserved");
  const save = dialog.getByRole("button", { name: "Save MCP servers" });
  await expect(save).toBeDisabled();

  // Valid JSON updates the generated session preview and saves.
  await editor.fill('{"docs": {"url": "https://docs.example.org/mcp"}}');
  await expect(dialog.locator("pre")).toContainText('"https://docs.example.org/mcp"');
  await expect(dialog.locator("pre")).toContainText('"rlab"');
  await expect(save).toBeEnabled();
  await save.click();
  await expect(dialog.getByText("Saved your MCP servers. New Claude Code sessions will include them.")).toBeVisible();
});

test("project and compute targets tabs validate TOML and save", async ({ page }) => {
  const dialog = await openSettings(page);

  await dialog.getByRole("tab", { name: "Project" }).click();
  const configEditor = dialog.getByRole("textbox", { name: "Project config" });
  await expect(configEditor).toHaveValue(/name = "LPL grid cells"/);
  await snap(page, "settings-project");

  await configEditor.fill("[project\nname = \"Broken\"");
  await expect(dialog.getByRole("alert")).toContainText("Line 1:");
  await expect(dialog.getByRole("button", { name: "Save project config" })).toBeDisabled();
  await dialog.getByRole("button", { name: "Discard" }).click();

  await dialog.getByRole("tab", { name: "Compute targets" }).click();
  const personal = dialog.getByRole("textbox", { name: "Your targets" });
  await expect(dialog.getByRole("textbox", { name: "Project targets" })).toHaveValue(/login\.hpc\.uni\.edu/);
  await snap(page, "settings-targets");

  await personal.fill('[targets.lab]\nkind = "ssh"\nhost = "gpu.lab"\nworkdir = "/work/me"\n');
  const saveButtons = dialog.getByRole("button", { name: "Save" });
  await saveButtons.nth(1).click();
  await expect(dialog.getByText("Saved your personal compute targets.")).toBeVisible();
});

test("appearance tab switches presets, applies custom colours, and honours text-size shortcuts", async ({ page }) => {
  const dialog = await openSettings(page);
  await dialog.getByRole("tab", { name: "Appearance" }).click();
  await expect(dialog.getByRole("radio", { name: "Graphite" })).toHaveAttribute("aria-checked", "true");

  await snap(page, "settings-appearance-dark");

  // Switch to Light theme and verify document variables & data-theme update.
  await dialog.getByRole("radio", { name: "Light" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await expect
    .poll(() => page.evaluate(() => document.documentElement.style.getPropertyValue("--rl-bg")))
    .toBe("#F6F7F9");
  await snap(page, "settings-appearance-light");

  // Switch to Nord, validate hex colour, apply custom accent, then reset to preset colours.
  await dialog.getByRole("radio", { name: "Nord" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  const accent = dialog.getByRole("textbox", { name: "Accent", exact: true });
  await accent.fill("#12");
  await expect(dialog.getByText("Enter six hexadecimal digits, like #2DD4BF.")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Apply colours" })).toBeDisabled();

  await accent.fill("#FF6B4A");
  await dialog.getByRole("button", { name: "Apply colours" }).click();
  await expect
    .poll(() => page.evaluate(() => document.documentElement.style.getPropertyValue("--rl-accent")))
    .toBe("#FF6B4A");
  await dialog.getByRole("button", { name: "Use the theme's colours" }).click();
  await expect
    .poll(() => page.evaluate(() => document.documentElement.style.getPropertyValue("--rl-accent")))
    .toBe("#88C0D0");

  // Text-size keyboard shortcuts: Ctrl+=, Ctrl+-, Ctrl+0.
  const textSize = dialog.getByRole("group", { name: "Text size" }).locator("output");
  await expect(textSize).toHaveText("16 px");
  await page.keyboard.press("Control+=");
  await expect(textSize).toHaveText("17 px");
  await page.keyboard.press("Control+-");
  await expect(textSize).toHaveText("16 px");
  await page.keyboard.press("Control+=");
  await expect(textSize).toHaveText("17 px");
  await page.keyboard.press("Control+0");
  await expect(textSize).toHaveText("16 px");
});

test("locked config warns and blocks saving; no-project mode keeps personal tabs working", async ({ page }) => {
  await page.addInitScript(() => {
    (window as { __settingsScenario?: Record<string, boolean> }).__settingsScenario = { locked: true, noUsage: true };
  });
  const dialog = await openSettings(page);
  await expect(dialog.getByRole("alert")).toContainText("Saving is off, so your agent settings are not replaced with defaults.");
  await expect(dialog.getByText("Usage appears here once a Claude session reports its limits.")).toBeVisible();
  await snap(page, "settings-locked");

  await dialog.getByRole("button", { name: "Fix it in Project" }).click();
  await expect(dialog.getByRole("tab", { name: "Project" })).toHaveAttribute("aria-selected", "true");

  await dialog.getByRole("tab", { name: "Core checker" }).click();
  const toggle = dialog.getByRole("switch", { name: "Independent checks" });
  await expect(toggle).toBeDisabled();
  await expect(toggle).not.toBeChecked();
});

test("a damaged personal settings file is reported and the tabs that write it do not save", async ({ page }) => {
  await page.addInitScript(() => {
    (window as { __settingsScenario?: Record<string, boolean> }).__settingsScenario = { brokenPersonal: true };
  });
  const dialog = await openSettings(page);
  await expect(dialog.getByRole("alert").first()).toContainText("Saving is off, so your personal settings are not replaced with defaults.");
  await dialog.getByRole("textbox", { name: "Claude Code" }).fill("sonnet");
  await expect(dialog.getByRole("button", { name: "Save agent settings" })).toBeDisabled();

  await dialog.getByRole("tab", { name: "Claude MCP" }).click();
  await expect(dialog.getByRole("alert").first()).toContainText("agent.json");
  await dialog.getByRole("textbox", { name: "MCP servers as JSON" }).fill('{"docs": {"url": "https://docs.example.org/mcp"}}');
  await expect(dialog.getByRole("button", { name: "Save MCP servers" })).toBeDisabled();
});

test("without a project, personal tabs stay available and project tabs explain why", async ({ page }) => {
  await page.addInitScript(() => {
    (window as { __settingsScenario?: Record<string, boolean> }).__settingsScenario = { noProject: true };
  });
  const dialog = await openSettings(page);
  await expect(dialog.getByText("No research project open; personal settings only")).toBeVisible();
  await dialog.getByRole("tab", { name: "Core checker" }).click();
  await expect(dialog.getByText("Open a project from the top bar to choose its core checker.")).toBeVisible();
  await dialog.getByRole("tab", { name: "Claude MCP" }).click();
  await expect(dialog.getByRole("textbox", { name: "MCP servers as JSON" })).toBeVisible();
});
