import { expect, test } from "@playwright/test";

test("Timeline shows plain-language step sections, folds bursts, and filters events", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Timeline" }).click();

  await expect(page.getByRole("heading", { name: "Smoke run and VRAM/time budget" })).toBeVisible();
  await expect(page.getByRole("radio", { name: /Key events/ })).toHaveAttribute("aria-checked", "true");
  await expect(page.locator("main").getByRole("heading", { name: "Independent check" })).toBeVisible();
  await expect(page.locator("main").getByRole("heading", { name: "Work" })).toBeVisible();

  // Expand a folded command burst to inspect individual mono commands.
  const commandsRow = page.getByRole("button", { name: /Ran 4 commands/ });
  await commandsRow.click();
  await expect(commandsRow).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByText("uv run pytest tests/test_lpl_convnet.py -q")).toBeVisible();

  await page.screenshot({ path: "e2e/screenshots/history-timeline-dark.png" });

  // Expand a folded file write burst.
  const filesRow = page.getByRole("button", { name: /Wrote 3 files/ });
  await filesRow.click();
  await expect(page.getByText("src/lpl/train_lpl.py")).toBeVisible();

  // Filter chips switch cleanly between event views.
  await page.getByRole("radio", { name: /Messages/ }).click();
  await expect(page.getByText(/Configured 8-layer LPL ConvNet/)).toBeVisible();
  await expect(page.getByRole("button", { name: /Ran 4 commands/ })).toHaveCount(0);

  await page.getByRole("radio", { name: /Commands/ }).click();
  await expect(page.getByText("rlab run --card r0010-smoke-run-and-vram-time --target hpc-sam --full")).toBeVisible();

  await page.getByRole("radio", { name: /Everything/ }).click();
  await expect(page.getByRole("button", { name: /Read 2 files/ })).toBeVisible();

  // Card with no trace shows the empty state.
  await page.locator("aside").first().getByRole("button", { name: /Full ConvNet reproduction/ }).click();
  await expect(page.getByText("Nothing has happened on this card yet")).toBeVisible();
});

test("Runs shows run cards, grouped per-layer metric tables, single-sample hiding, and uPlot charts", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Runs" }).click();

  await expect(page.getByRole("heading", { name: /Runs of Smoke run and VRAM\/time budget/ })).toBeVisible();
  const r4 = page.getByRole("article", { name: "Run r4" });
  await expect(r4).toContainText("Sam's HPC");
  await expect(r4).toContainText("797791");
  await expect(r4).toContainText("Succeeded");

  // Grouped per-layer table has l1..l8 columns and formatted 3-4 sig fig numbers.
  const finalSection = r4.getByRole("region", { name: "Final values" });
  await expect(finalSection.getByRole("columnheader", { name: "l1" })).toBeVisible();
  await expect(finalSection.getByRole("columnheader", { name: "l8" })).toBeVisible();
  await expect(finalSection).toContainText("probe_acc");
  await expect(finalSection).toContainText("0.231");
  await expect(finalSection).toContainText("0.2656");

  // Multi-sample scalar table shows Last, Min, Max, Samples.
  const overallSection = r4.getByRole("region", { name: "Overall" });
  await expect(overallSection.getByRole("columnheader", { name: "Min" })).toBeVisible();
  await expect(overallSection.getByRole("columnheader", { name: "Max" })).toBeVisible();

  await page.screenshot({ path: "e2e/screenshots/history-runs-values-dark.png" });

  // Single-sample run hides Min/Max/Samples columns.
  const r3 = page.getByRole("article", { name: "Run r3" });
  await r3.getByRole("button", { name: /r3/ }).click();
  await expect(r3.getByRole("columnheader", { name: "Value" })).toBeVisible();
  await expect(r3.getByRole("columnheader", { name: "Min" })).toHaveCount(0);

  // Charts view renders uPlot canvases and series legends.
  await r4.getByRole("tab", { name: "Charts" }).click();
  await expect(r4.locator("figure canvas")).toHaveCount(4);
  await expect(r4.locator("figcaption", { hasText: "loss" })).toBeVisible();
  await expect(r4.locator("figcaption", { hasText: "epoch_seconds" })).toBeVisible();

  await page.screenshot({ path: "e2e/screenshots/history-runs-charts-dark.png" });

  // Card with no runs shows empty state.
  await page.locator("aside").first().getByRole("button", { name: /Full ConvNet reproduction/ }).click();
  await expect(page.getByText("No runs yet")).toBeVisible();
});

test("Runs renders cleanly in light theme", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/");
  await page.getByRole("tab", { name: "Runs" }).click();
  const r4 = page.getByRole("article", { name: "Run r4" });
  await r4.getByRole("tab", { name: "Charts" }).click();
  await expect(r4.locator("figure canvas")).toHaveCount(4);
  await page.screenshot({ path: "e2e/screenshots/history-runs-light.png" });
});

test("Review shows gates, findings with suggested fixes, checker errors, and starts a check", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Review" }).click();

  await expect(page.getByRole("heading", { name: /Review of Smoke run and VRAM\/time budget/ })).toBeVisible();
  await expect(page.getByText("Failed at check #1")).toBeVisible();
  await expect(page.getByRole("heading", { name: /Independent check #1 failed — 3 findings/ })).toBeVisible();
  await expect(page.getByText("src/lpl/probe_eval.py:118")).toBeVisible();
  await expect(page.getByText(/Fit the linear probe on the frozen training split/)).toBeVisible();

  await page.screenshot({ path: "e2e/screenshots/history-review-dark.png" });

  await page.getByRole("button", { name: /Reviewed 3 files/ }).click();
  await expect(page.getByText("configs/smoke_bf16.yaml", { exact: true })).toBeVisible();

  // Switch to a card with a previous checker error and start the check.
  await page.locator("aside").first().getByRole("button", { name: /Ablate the decorrelation term/ }).click();
  await expect(page.getByText("The last check could not finish")).toBeVisible();
  await expect(page.getByText(/Codex timed out after 180 s/)).toBeVisible();

  await page.getByRole("button", { name: "Run the check" }).click();
  await expect(page.getByText("The independent check is running")).toBeVisible();
});

test("Decision log groups by day, filters by category, and searches text", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Decision log" }).click();

  await expect(page.getByRole("heading", { name: "Decision log" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Today" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Yesterday" })).toBeVisible();
  await expect(page.getByText(/Because batch size 256 hit 7.94 GiB/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Open file" })).toBeEnabled();

  await page.screenshot({ path: "e2e/screenshots/history-decisions-dark.png" });

  // Filter to Your choices.
  await page.getByRole("radio", { name: /Your choices/ }).click();
  await expect(page.getByText(/Approved batch size/)).toBeVisible();
  await expect(page.getByText(/Switched smoke target/)).toHaveCount(0);

  // Filter back to Everything and search.
  await page.getByRole("radio", { name: /Everything/ }).click();
  const search = page.getByLabel("Search the decision log");
  await search.fill("probe_eval.py");
  await expect(page.getByText(/Independent check #1 failed/)).toBeVisible();
  await expect(page.getByText(/Approved batch size/)).toHaveCount(0);

  // Unmatched query shows empty state and reset button.
  await search.fill("zzz-no-match");
  await expect(page.getByText("No entries match")).toBeVisible();
  await page.getByRole("button", { name: "Show everything" }).click();
  await expect(page.getByText(/Approved batch size/)).toBeVisible();
});

test("a file in the Timeline opens in the preferred editor, and the menu offers the others", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Timeline" }).click();
  const filesRow = page.getByRole("button", { name: /Wrote 3 files/ });
  await filesRow.click();
  const path = "/projects/lpl/src/lpl/train_lpl.py";
  await page.getByTitle(`Open in VS Code: ${path}`).first().click();
  await page.getByRole("button", { name: `Other ways to open ${path}` }).click();
  await expect(page.getByRole("menuitem", { name: "Cursor" })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Show in folder" })).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots/timeline-open-file.png", animations: "disabled" });
  await page.getByRole("menuitem", { name: "Cursor" }).click();
  const opened = await page.evaluate(() => (window as unknown as { openedFiles: [string, string][] }).openedFiles);
  expect(opened).toEqual([
    [path, "vs-code"],
    [path, "cursor"],
  ]);
  await expect(page.getByTitle(`Open in Cursor: ${path}`).first()).toBeAttached();
});

test("a run whose files changed after it ended is flagged until the researcher accepts them", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Runs" }).click();
  const run = page.getByRole("article", { name: "Run r4" });
  await expect(run.getByRole("alert")).toContainText("metrics.jsonl changed after this run ended");
  await expect(run.getByRole("button", { name: "Accept these files" })).toBeDisabled();
  await page.screenshot({ path: "e2e/screenshots/runs-changed-files.png", animations: "disabled" });
  await run.getByLabel("Why these files can be trusted").fill("Recovered from the job's open output; prefix matches byte for byte");
  await run.getByRole("button", { name: "Accept these files" }).click();
  await expect(run.getByRole("alert")).toHaveCount(0);
});
