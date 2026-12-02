import { expect, test, type Page } from "@playwright/test";

const shot = (name: string) => `e2e/screenshots/agents-${name}.png`;
const feedPage = (card: string) => `/e2e/agents-harness.html?card=${card}`;

declare global {
  interface Window {
    sentNotifications?: string[];
  }
}

// Desktop notifications go through `window.Notification` in the webview; record them.
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const sent: string[] = [];
    window.sentNotifications = sent;
    class RecordedNotification {
      static permission = "granted";
      static requestPermission = async () => "granted";
      constructor(title: string) {
        sent.push(title);
      }
    }
    Object.defineProperty(window, "Notification", { value: RecordedNotification });
  });
});

async function mock(page: Page, call: string) {
  await page.waitForFunction(() => Boolean((window as unknown as { hlabAgentsMock?: unknown }).hlabAgentsMock));
  await page.evaluate(call);
}

test.describe("project chat", () => {
  test("shows the lead's conversation, usage and session settings in plain words", async ({ page }) => {
    await page.goto("/");
    const chat = page.locator("aside").last();
    await expect(chat.getByRole("heading", { name: "Project chat" })).toBeVisible();
    await expect(chat.getByText("Two of six substeps are done.")).toBeVisible();
    await expect(chat.getByText("Checking the workflow's progress")).toBeVisible();
    await expect(chat.getByRole("meter", { name: "5-hour usage" })).toContainText("62%");
    await expect(chat.getByRole("combobox", { name: "Model" })).toContainText("Opus");
    await expect(chat).not.toContainText("mcp__");
    await page.screenshot({ path: shot("chat") });
  });

  test("a message appears at once and the lead's reply follows", async ({ page }) => {
    await page.goto("/");
    const box = page.getByRole("textbox", { name: "Message the lead" });
    await box.fill("How long will the full run take?");
    await box.press("Enter");
    await expect(page.locator("[data-entry=user]").last()).toContainText("How long will the full run take?");
    await expect(box).toHaveValue("");
    await expect(page.locator("aside").last().getByRole("button", { name: "Interrupt" })).toBeVisible();
    await page.screenshot({ path: shot("chat-working") });
    await expect(page.getByText("The full run needs about")).toBeVisible();
  });

  test("an image on the clipboard is attached when pasted, and text still pastes as text", async ({ page }) => {
  await page.goto("/");
  const box = page.getByRole("textbox", { name: "Message the lead" });
  await box.click();
  // A paste with no text: the image comes from the system clipboard.
  await box.evaluate((element) => {
    element.dispatchEvent(new ClipboardEvent("paste", { clipboardData: new DataTransfer(), bubbles: true, cancelable: true }));
  });
  await expect(page.getByText("pasted-1795900000000.png")).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots/agents-pasted-image.png" });
  await box.fill("");
  await box.evaluate((element) => {
    const data = new DataTransfer();
    data.setData("text/plain", "plain words");
    element.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  });
  await expect(page.getByText("pasted-1795900000000.png")).toHaveCount(1);
});

test("the model can be switched from the session settings", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("combobox", { name: "Model" }).click();
    await page.getByRole("option", { name: "Sonnet" }).click();
    await expect(page.getByRole("combobox", { name: "Model" })).toContainText("Sonnet");
  });

  test("at the usage limit it offers the other backends and a snooze", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.hitLimit()");
    const banner = page.getByRole("region", { name: "Usage limit reached" });
    await expect(banner).toContainText("Your Claude usage limit is reached.");
    await expect(banner.getByRole("button", { name: "Use Codex" })).toBeVisible();
    await expect(page.getByText("Usage limit reached").first()).toBeVisible();
    await page.screenshot({ path: shot("limit") });
    await banner.getByRole("button", { name: "Snooze until reset" }).click();
    await expect(page.getByRole("region", { name: "Snoozed" })).toContainText("It resumes by itself in");
    await page.getByRole("button", { name: "Cancel snooze" }).click();
    await mock(page, "window.hlabAgentsMock.hitLimit()");
    await page.getByRole("button", { name: "Use Codex" }).click();
    await expect(page.getByText("Handed off to Codex.")).toBeVisible();
  });

  test("a permission request shows exactly what it would run, and can be denied", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.askPermission('lead')");
    const request = page.getByRole("region", { name: "Waiting for you" });
    await expect(request).toContainText("Allow it? Running a command");
    await expect(request).toContainText("rm -rf runs/r3/checkpoints");
    await expect(request).not.toContainText("Tool:");
    await page.screenshot({ path: shot("permission") });
    await request.getByRole("button", { name: "Deny" }).click();
    await expect(request).toBeHidden();
  });

  test("attached files show as chips that can be removed", async ({ page }) => {
    await page.goto("/");
    await page.locator("aside").last().getByRole("button", { name: "Attach files" }).click();
    const files = page.getByRole("list", { name: "Attached files" });
    await expect(files).toContainText("lpl-2023.pdf");
    await expect(files).toContainText("table2.png");
    await files.getByRole("button", { name: "Remove table2.png" }).click();
    await expect(files).not.toContainText("table2.png");
  });

  test("the light theme reads as well", async ({ page }) => {
    await page.emulateMedia({ colorScheme: "light" });
    await page.goto("/");
    await expect(page.getByText("Two of six substeps are done.")).toBeVisible();
    await page.screenshot({ path: shot("chat-light") });
  });
});

test.describe("activity button", () => {
  test("lists what is going on and jumps to the substep", async ({ page }) => {
    await page.goto("/");
    const button = page.getByRole("button", { name: "What is running" });
    await expect(button).toContainText("1 agent working");
    await expect(page.getByText(/GPU 87% · 6\.1\/8\.0 GiB/)).toBeVisible();
    await button.click();
    const row = page.getByRole("menuitem", { name: /Smoke run and VRAM/ });
    await expect(row).toContainText("Running a command");
    await page.screenshot({ path: shot("activity-menu") });
    await page.getByRole("button", { name: "Hide the project chat" }).press("Escape");
    await button.click();
    await page.getByRole("menuitem", { name: /Smoke run and VRAM/ }).click();
    await expect(page.locator("aside").first().getByRole("button", { name: /Smoke run/ })).toHaveAttribute("aria-current", "true");
  });

  test("going to the lead from the plan page closes it and opens the project chat", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.ask('lead')");
    await expect(page.getByRole("dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Hide the project chat" }).click();
    await page.getByRole("button", { name: "Plan from prompt" }).click();
    await expect(page.getByRole("heading", { name: "Project chat" })).toBeHidden();
    await page.getByRole("button", { name: "What is running" }).click();
    await page.getByRole("menuitem", { name: /The lead/ }).click();
    const chat = page.locator("aside").last();
    await expect(chat.getByRole("heading", { name: "Project chat" })).toBeVisible();
    await expect(chat.getByRole("region", { name: "Waiting for you" })).toContainText("It asks you");
  });

  test("going to a substep from the plan page shows it on the board", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "Plan from prompt" }).click();
    await page.getByRole("button", { name: "What is running" }).click();
    await page.getByRole("menuitem", { name: /Smoke run and VRAM/ }).click();
    await expect(page.locator("aside").first().getByRole("button", { name: /Smoke run/ })).toHaveAttribute("aria-current", "true");
  });

  test("the chat button hides and shows the project chat", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "Hide the project chat" }).click();
    await expect(page.getByRole("heading", { name: "Project chat" })).toBeHidden();
    await page.getByRole("button", { name: "Show the project chat" }).click();
    await expect(page.getByRole("heading", { name: "Project chat" })).toBeVisible();
  });
});

test.describe("question pop-up", () => {
  test("pops up over the window, Later puts it off, and the chat still answers it", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.ask('lead')");
    const popup = page.getByRole("dialog");
    await expect(popup).toContainText("from The lead");
    await expect(popup).toContainText("Recommended");
    await expect(popup.getByRole("heading")).toHaveText("Should the probes use a stratified split?");
    await expect.poll(() => popup.evaluate((el) => getComputedStyle(el).opacity)).toBe("1");
    await page.screenshot({ path: shot("question") });
    await page.keyboard.press("Escape");
    await expect(popup).toBeHidden();
    const request = page.getByRole("region", { name: "Waiting for you" });
    await request.getByRole("radio", { name: /Random/ }).click();
    await request.getByRole("button", { name: "Answer" }).click();
    await expect(page.locator("[data-entry=question]").last()).toContainText("You answered: Random");
    expect(await page.evaluate(() => window.sentNotifications)).toEqual(["The lead asks"]);
  });

  test("a double-click answers at once and typed text wins over a picked option", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.ask('r0012-layer-probe-analysis')");
    await mock(page, "window.hlabAgentsMock.ask('lead', 'Freeze the encoder?')");
    const popup = page.getByRole("dialog");
    await expect(popup).toContainText("2 waiting");
    await expect(popup).toContainText("from Layer-wise linear probe analysis");
    await popup.getByRole("radio", { name: /Stratified/ }).dblclick();
    await expect(popup.getByRole("heading")).toHaveText("Freeze the encoder?");
    await popup.getByRole("radio", { name: /Random/ }).click();
    await popup.getByRole("textbox", { name: "Your answer" }).fill("Freeze it for the first 10 epochs");
    await popup.getByRole("textbox", { name: "Your answer" }).press("Enter");
    await expect(popup).toBeHidden();
    await expect(page.locator("[data-entry=question]").last()).toContainText("Freeze it for the first 10 epochs");
    expect(await page.evaluate(() => window.sentNotifications?.length)).toBe(2);
  });

  test("answering with nothing picked says what to do", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.ask('lead')");
    await page.getByRole("dialog").getByRole("button", { name: "Answer" }).click();
    await expect(page.getByRole("dialog")).toContainText("Pick an option or write an answer first.");
  });

  test("Enter on the focused first option answers with it", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.ask('lead')");
    const popup = page.getByRole("dialog");
    await expect(popup.getByRole("radio", { name: /Stratified/ })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(popup).toBeHidden();
    await expect(page.locator("[data-entry=question]").last()).toContainText("You answered: Stratified (Recommended)");
  });

  test("Enter on Later puts the question off instead of answering it", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.ask('lead')");
    const popup = page.getByRole("dialog");
    await popup.getByRole("radio", { name: /Random/ }).click();
    await popup.getByRole("button", { name: "Later" }).focus();
    await page.keyboard.press("Enter");
    await expect(popup).toBeHidden();
    await expect(page.getByRole("region", { name: "Waiting for you" })).toContainText("It asks you");
    await expect(page.locator("[data-entry=question]")).toHaveCount(0);
  });

  test("a question from another agent with the same request id still pops up", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.ask('lead', 'Which split?', 'ask:1')");
    const popup = page.getByRole("dialog");
    await expect(popup.getByRole("heading")).toHaveText("Which split?");
    await popup.getByRole("button", { name: "Later" }).click();
    await expect(popup).toBeHidden();
    await mock(page, "window.hlabAgentsMock.ask('r0012-layer-probe-analysis', 'Freeze the encoder?', 'ask:1')");
    await expect(popup.getByRole("heading")).toHaveText("Freeze the encoder?");
    expect(await page.evaluate(() => window.sentNotifications)).toEqual(["The lead asks", "Layer-wise linear probe analysis asks"]);
  });

  test("files can go with an answer", async ({ page }) => {
    await page.goto("/");
    await mock(page, "window.hlabAgentsMock.ask('lead')");
    const popup = page.getByRole("dialog");
    await popup.getByRole("button", { name: "Attach files" }).click();
    const files = popup.getByRole("list", { name: "Attached files" });
    await expect(files).toContainText("table2.png");
    await files.getByRole("button", { name: "Remove lpl-2023.pdf" }).click();
    await popup.getByRole("radio", { name: /Random/ }).dblclick();
    await expect(popup).toBeHidden();
    const answered = page.locator("[data-entry=question]").last();
    await expect(answered).toContainText("Random");
    await expect(answered).toContainText("table2.png");
    await expect(answered).not.toContainText("lpl-2023.pdf");
  });
});

test.describe("substep feed", () => {
  test("a working substep shows its live elapsed time and its latest activity", async ({ page }) => {
    await page.goto(feedPage("r0010-smoke-run-and-vram-time"));
    const status = page.getByRole("region", { name: "Status" });
    await expect(status).toContainText("Running a command");
    await expect(status).toContainText(/3 min 0\d s/);
    await expect(page.getByRole("progressbar", { name: "Working" })).toBeVisible();
    await expect(page.getByText("Updating its time estimate")).toBeVisible();
    await page.screenshot({ path: shot("feed-working"), fullPage: true });
    await page.getByRole("button", { name: "Show 12 earlier items" }).click();
    await expect(page.getByText("Reading notes 1.md")).toBeVisible();
  });

  test("a note reaches the agent and the box clears", async ({ page }) => {
    await page.goto(feedPage("r0010-smoke-run-and-vram-time"));
    const box = page.getByRole("textbox", { name: "Note to this substep's agent" });
    await box.fill("Also log tokens per second.");
    await box.press("Enter");
    await expect(page.locator("[data-entry=user]").last()).toContainText("Also log tokens per second.");
    await expect(box).toHaveValue("");
  });

  test("a done substep says it passed its check and reopens with notes", async ({ page }) => {
    await page.goto(feedPage("r0009-lpl-convnet-implementation"));
    await expect(page.getByRole("region", { name: "Status" })).toContainText("Done · passed its check");
    await expect(page.getByRole("button", { name: "Start" })).toBeHidden();
    await expect(page.getByText("It answers without changing its files.")).toBeVisible();
    await page.screenshot({ path: shot("feed-done"), fullPage: true });
    await page.getByRole("button", { name: "Reopen with notes…" }).click();
    const notes = page.getByRole("textbox", { name: "What should change" });
    await notes.fill("Use five seeds and report the spread.");
    await page.screenshot({ path: shot("feed-reopen"), fullPage: true });
    await notes.press("Control+Enter");
    await expect(page.getByRole("region", { name: "Status" })).toContainText("Thinking");
    await expect(page.locator("[data-entry=user]").last()).toContainText("Use five seeds");
  });

  test("a substep waiting for its check can retry the checker or skip it after confirming", async ({ page }) => {
    await page.goto(feedPage("r0013-ablate-decorrelation"));
    await expect(page.getByRole("region", { name: "Status" })).toContainText("Waiting for its check");
    await expect(page.getByText("The checker could not run: Codex reached its usage limit")).toBeVisible();
    await page.screenshot({ path: shot("feed-check"), fullPage: true });
    await page.getByRole("button", { name: "Skip the check…" }).click();
    await expect(page.getByText("recorded as skipped, never as passed")).toBeVisible();
    await page.getByRole("button", { name: "Keep waiting" }).click();
    await page.getByRole("button", { name: "Retry check" }).click();
    await expect(page.getByRole("region", { name: "Status" })).toContainText("Being checked");
    await page.getByRole("button", { name: "Skip the check…" }).click();
    await page.getByRole("button", { name: "Skip the check", exact: true }).click();
    await expect(page.getByRole("region", { name: "Status" })).toContainText("Done without its check");
  });

  test("a paused substep starts again and can move to another backend", async ({ page }) => {
    await page.goto(feedPage("r0011-full-convnet-reproduction"));
    await expect(page.getByRole("region", { name: "Status" })).toContainText("Paused");
    const runsOn = page.getByRole("radiogroup", { name: "Runs on" });
    await expect(runsOn.getByRole("radio", { checked: true })).toHaveText("Codex");
    await expect(page.getByText("No activity yet")).toBeVisible();
    await page.screenshot({ path: shot("feed-paused"), fullPage: true });
    await runsOn.getByRole("radio", { name: "Claude" }).click();
    await expect(runsOn.getByRole("radio", { checked: true })).toHaveText("Claude");
    await page.getByRole("button", { name: "Start" }).click();
    await expect(page.getByRole("button", { name: "Stop" })).toBeVisible();
    await runsOn.getByRole("radio", { name: "AGY" }).click();
    await expect(page.getByText("Switches to AGY when this turn ends")).toBeVisible();
  });

  test("an agent that stopped early can be told to continue", async ({ page }) => {
    await page.goto(feedPage("r0012-layer-probe-analysis"));
    await expect(page.getByRole("region", { name: "Status" })).toContainText("Stopped before finishing its step");
    await page.screenshot({ path: shot("feed-stopped-early"), fullPage: true });
    await page.getByRole("button", { name: "Continue" }).click();
    await expect(page.getByRole("region", { name: "Status" })).toContainText("Thinking");
  });

  test("a done substep with no conversation does not invite starting it", async ({ page }) => {
    await page.goto(feedPage("r0008-data-pipeline"));
    await expect(page.getByText("No conversation was recorded.")).toBeVisible();
    await expect(page.getByText("start it with your instructions")).toBeHidden();
  });

  test("a saved conversation that cannot be read says so", async ({ page }) => {
    await page.goto(feedPage("r0011-full-convnet-reproduction"));
    await mock(page, "window.hlabAgentsMock.breakHistory('r0011-full-convnet-reproduction')");
    await expect(page.getByRole("alert")).toContainText("The saved conversation could not be read");
    await expect(page.getByText("No activity yet")).toBeHidden();
  });

  test("Enter on Skip skips the question without answering it", async ({ page }) => {
    await page.goto(feedPage("r0012-layer-probe-analysis"));
    await mock(page, "window.hlabAgentsMock.ask('r0012-layer-probe-analysis')");
    await expect(page.getByRole("dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    const request = page.getByRole("region", { name: "Waiting for you" });
    await request.getByRole("radio", { name: /Random/ }).click();
    await request.getByRole("button", { name: "Skip" }).focus();
    await page.keyboard.press("Enter");
    await expect(request).toBeHidden();
    await expect(page.locator("[data-entry=question]")).toHaveCount(0);
  });

  test("a question in the feed is answered there too", async ({ page }) => {
    await page.goto(feedPage("r0012-layer-probe-analysis"));
    await mock(page, "window.hlabAgentsMock.ask('r0012-layer-probe-analysis')");
    await expect(page.getByRole("dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toBeHidden();
    const request = page.getByRole("region", { name: "Waiting for you" });
    await expect(request).toContainText("It asks you");
    await page.screenshot({ path: shot("feed-question"), fullPage: true });
    await request.getByRole("radio", { name: /Stratified/ }).focus();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page.locator("[data-entry=question]").last()).toContainText("You answered: Random");
  });

  test("tool calls expand to show output and Up arrow recalls prior messages", async ({ page }) => {
    await page.goto(feedPage("r0010-smoke-run-and-vram-time"));
    const toolButton = page.locator("[data-entry=tool] button", { hasText: "uv run python -m train" });
    await expect(toolButton).toHaveAttribute("aria-expanded", "false");
    await toolButton.click();
    await expect(toolButton).toHaveAttribute("aria-expanded", "true");
    await expect(page.getByText("peak_vram=6.1GiB")).toBeVisible();

    const box = page.getByRole("textbox", { name: "Note to this substep's agent" });
    await box.fill("draft in progress");
    await box.press("ArrowUp");
    await expect(box).toHaveValue("Keep the batch at 64 and log peak VRAM every 50 steps.");
    await box.press("ArrowDown");
    await expect(box).toHaveValue("draft in progress");
  });
});
