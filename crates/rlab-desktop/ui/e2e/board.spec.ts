import { expect, test, type Page } from "@playwright/test";

const shot = (name: string) => `e2e/screenshots/board-${name}.png`;
const board = (page: Page) => page.getByRole("navigation", { name: "Workflow steps" });
const graph = (page: Page) => page.getByRole("region", { name: "Workflow graph" });

test.beforeEach(async ({ page }) => {
  // Folds and zoom are remembered; every test starts from a fresh window.
  await page.addInitScript(() => {
    if (!sessionStorage.getItem("started")) {
      localStorage.removeItem("rlab.board.folds");
      sessionStorage.setItem("started", "1");
    }
  });
});

test("the board shows the workflow's major steps with each substep's live status", async ({ page }) => {
  await page.goto("/");
  const list = board(page);
  await expect(list.getByRole("heading", { name: /Reproduce Latent Predictive Learning/ })).toBeVisible();
  await expect(list.getByRole("button", { name: /Set up/ })).toHaveAttribute("aria-expanded", "true");
  const smoke = list.getByRole("button", { name: /Smoke run and VRAM/ });
  await expect(smoke).toContainText("Working");
  await expect(smoke).toContainText("Running pytest tests/test_lpl.py");
  await expect(smoke).toHaveAttribute("aria-current", "true");
  await expect(list.getByRole("button", { name: /Full ConvNet reproduction/ })).toContainText("Codex");
  await expect(list).not.toContainText("Planned");
  await expect(list.getByText("2 of 7 done")).toBeVisible();
  await page.screenshot({ path: shot("workflow") });

  await list.getByRole("button", { name: "More" }).click();
  await expect(list).toContainText("what the decorrelation term contributes.");
  await list.getByRole("button", { name: "Less" }).click();
});

test("picking a substep opens it in the playbook, and arrow keys move through the board", async ({ page }) => {
  await page.goto("/");
  const list = board(page);
  await list.getByRole("button", { name: /Full ConvNet reproduction/ }).click();
  await expect(list.getByRole("button", { name: /Full ConvNet reproduction/ })).toHaveAttribute("aria-current", "true");
  await expect(page.getByRole("heading", { level: 2, name: "Full ConvNet reproduction" })).toBeVisible();
  await expect(page.getByText("Starts once these pass their checks")).toBeVisible();

  await page.keyboard.press("ArrowDown");
  await expect(list.locator("[aria-current=true]")).toContainText("Layer-wise linear probe analysis");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(list.locator("[aria-current=true]")).toContainText("Ablate the decorrelation term");
  await expect(page.getByRole("heading", { level: 2, name: "Ablate the decorrelation term" })).toBeVisible();
});

test("search and the status filter narrow the board, and say when nothing matches", async ({ page }) => {
  await page.goto("/");
  const list = board(page);
  await page.getByRole("textbox", { name: "Find a step" }).fill("probe");
  await expect(list.getByRole("button", { name: /Layer-wise linear probe/ })).toBeVisible();
  await expect(list.getByRole("button", { name: /Smoke run/ })).toHaveCount(0);
  await page.getByRole("textbox", { name: "Find a step" }).fill("");

  await page.getByRole("radio", { name: /Needs you/ }).click();
  await expect(list.getByRole("button", { name: /Layer-wise linear probe/ })).toBeVisible();
  await expect(list.getByRole("button", { name: /Baseline ResNet/ })).toHaveCount(0);
  await page.screenshot({ path: shot("filtered") });
  await page.getByRole("radio", { name: /Needs you/ }).click();

  await page.getByRole("textbox", { name: "Find a step" }).fill("zzz");
  await expect(page.getByText("Nothing matches")).toBeVisible();
  await page.screenshot({ path: shot("no-match") });
  await page.getByRole("button", { name: "Show everything" }).click();
  await expect(list.getByRole("button", { name: /Smoke run/ })).toBeVisible();
});

test("a folded major step stays folded after a restart", async ({ page }) => {
  await page.goto("/");
  const list = board(page);
  await list.getByRole("button", { name: /Set up/ }).click();
  await expect(list.getByRole("button", { name: /STL-10 data pipeline/ })).toHaveCount(0);
  await page.reload();
  await expect(list.getByRole("button", { name: /Set up/ })).toHaveAttribute("aria-expanded", "false");
  await expect(list.getByRole("button", { name: /Smoke run/ })).toBeVisible();
});

test("clicking a graph tile selects its substep", async ({ page }) => {
  await page.goto("/");
  const tiles = graph(page);
  await expect(tiles.getByRole("button", { name: /Smoke run and VRAM.*Working/ })).toHaveAttribute("aria-current", "true");
  await tiles.getByRole("button", { name: /Layer-wise linear probe analysis/ }).click();
  await expect(board(page).getByRole("button", { name: /Layer-wise linear probe/ })).toHaveAttribute("aria-current", "true");
  await expect(tiles.getByRole("button", { name: /Layer-wise linear probe analysis/ })).toHaveAttribute("aria-current", "true");
  await page.waitForTimeout(400);
  await page.screenshot({ path: shot("playbook") });
  await tiles.screenshot({ path: shot("graph") });
});

test("a dragged tile stays where it was dropped until Reset layout", async ({ page }) => {
  await page.goto("/");
  const tile = graph(page).getByRole("button", { name: /LPL ConvNet implementation/ });
  const before = await tile.boundingBox();
  if (!before) throw new Error("the tile is not on screen");
  await page.mouse.move(before.x + 40, before.y + 20);
  await page.mouse.down();
  await page.mouse.move(before.x + 90, before.y + 140, { steps: 8 });
  await page.mouse.up();
  const reset = graph(page).getByRole("button", { name: "Reset layout" });
  await expect(reset).toBeVisible();
  const after = await tile.boundingBox();
  expect(after && Math.abs(Math.round(after.y - before.y) - 120)).toBeLessThanOrEqual(4);
  // The drag did not count as a click on the tile.
  await expect(board(page).getByRole("button", { name: /Smoke run/ })).toHaveAttribute("aria-current", "true");
  await graph(page).screenshot({ path: shot("graph-moved") });

  await reset.click();
  await expect(reset).toHaveCount(0);
});

test("the graph zooms and folds away", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Zoom out" }).click();
  await expect(graph(page)).toContainText("83%");
  await page.getByRole("button", { name: "Fit the graph to the width" }).click();
  await graph(page).getByRole("button", { name: "Workflow graph" }).click();
  await expect(graph(page).getByRole("button", { name: /Smoke run/ })).toHaveCount(0);
});

test("a playbook step unfolds to show its events", async ({ page }) => {
  await page.goto("/");
  const step = page.getByRole("button", { name: /Do the work/ });
  await expect(step).toContainText("Current step");
  await step.click();
  await expect(step).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByRole("button", { name: /Open in Timeline/ })).toBeVisible();
  await page.getByRole("button", { name: /Do the work/ }).scrollIntoViewIfNeeded();
  await page.getByRole("heading", { name: "Playbook steps" }).scrollIntoViewIfNeeded();
  await page.waitForTimeout(400);
  await page.screenshot({ path: shot("step-open") });
  await step.click();
  await expect(step).toHaveAttribute("aria-expanded", "false");
});

test("the workflow column hides and comes back", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Hide the workflow" }).click();
  await expect(board(page)).toHaveCount(0);
  await page.screenshot({ path: shot("hidden") });
  await page.getByRole("button", { name: "Show the workflow" }).click();
  await expect(board(page)).toBeVisible();
});

test("without a workflow the board offers to plan one, and lists earlier work", async ({ page }) => {
  await page.goto("/?board=no-workflow");
  await expect(page.getByText("No workflow yet")).toBeVisible();
  await expect(board(page).getByRole("button", { name: /Baseline ResNet-18.*Prior task/ })).toBeVisible();
  await expect(page.getByText("Pick a step to see its playbook")).toBeVisible();
  await page.screenshot({ path: shot("no-workflow") });
});

test("a planner shows as Planning and opens its plan review", async ({ page }) => {
  await page.goto("/?board=planner");
  await expect(board(page).getByRole("button", { name: /Scale LPL to ImageNet-100.*Planning/ })).toHaveAttribute("aria-current", "true");
  await expect(page.getByRole("button", { name: /Approve workflow/ })).toBeVisible();
  await expect(board(page).getByText("A plan is being drafted")).toBeVisible();
  await expect(board(page).getByText("No workflow yet")).toHaveCount(0);
  await expect(board(page).getByRole("button", { name: "Review the plan" })).toBeVisible();
  await page.screenshot({ path: shot("planner") });
});

test("a discarded plan offers a new prompt instead of a review", async ({ page }) => {
  await page.goto("/?board=discarded");
  await expect(board(page).getByRole("button", { name: /Scale LPL to ImageNet-100/ })).toHaveCount(0);
  await expect(page.getByText("This plan was discarded")).toBeVisible();
  await expect(page.getByRole("button", { name: /Approve workflow/ })).toHaveCount(0);
  await page.screenshot({ path: shot("discarded-plan") });
});

test("a task outside the workflow shows its playbook steps", async ({ page }) => {
  await page.goto("/?board=task");
  await expect(page.getByRole("heading", { level: 1, name: "Baseline ResNet-18 on STL-10" })).toBeVisible();
  await expect(page.getByText("3 of 3 done")).toBeVisible();
  await page.screenshot({ path: shot("task") });
});

test("loading, error and no-project states", async ({ page }) => {
  await page.goto("/?board=slow");
  await expect(page.getByLabel("Loading the workflow")).toBeVisible();
  await expect(page.getByLabel("Loading the playbook")).toBeVisible();
  await page.screenshot({ path: shot("loading") });

  await page.goto("/?board=error");
  await expect(page.getByText("The workflow could not be read.")).toBeVisible();
  await expect(page.getByText("The playbook could not be read.")).toBeVisible();
  await page.screenshot({ path: shot("error") });

  await page.goto("/?board=no-project");
  await expect(page.getByText("No research project open").first()).toBeVisible();
  await page.screenshot({ path: shot("no-project") });
});

test("light theme", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("rlab.theme", "light"));
  await page.goto("/");
  await expect(board(page).getByRole("button", { name: /Smoke run/ })).toBeVisible();
  await page.screenshot({ path: shot("workflow-light") });
});

test("the workflow graph can be made taller or shorter, and remembers it", async ({ page }) => {
  await page.goto("/");
  const handle = page.getByRole("separator", { name: "Graph height" });
  const view = page.locator(".cursor-grab").first();
  const before = (await view.boundingBox())!.height;
  await handle.focus();
  await page.keyboard.press("Shift+ArrowUp");
  await expect.poll(async () => (await view.boundingBox())!.height).toBeLessThan(before);
  const box = (await handle.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2 - 60, { steps: 4 });
  await page.mouse.up();
  const shorter = (await view.boundingBox())!.height;
  expect(shorter).toBeLessThan(before - 100);
  await page.reload();
  await expect.poll(async () => Math.round((await page.locator(".cursor-grab").first().boundingBox())!.height)).toBe(Math.round(shorter));
  await page.screenshot({ path: "e2e/screenshots/board-graph-resized.png", animations: "disabled" });
});

test("several steps can be selected and acted on from a right-click menu", async ({ page }) => {
  await page.goto("/");
  const steps = page.getByRole("navigation", { name: "Workflow steps" });
  await steps.getByRole("button", { name: /Smoke run and VRAM/ }).click({ modifiers: ["ControlOrMeta"] });
  await steps.getByRole("button", { name: /Layer-wise linear probe/ }).click({ modifiers: ["ControlOrMeta"] });
  await expect(page.getByRole("toolbar", { name: "Selected substeps" })).toContainText("2 selected");
  await steps.getByRole("button", { name: /Layer-wise linear probe/ }).click({ button: "right" });
  const menu = page.getByRole("menu");
  await expect(menu.getByRole("menuitem", { name: /Start.*1 can start/ })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: /Stop.*1 running/ })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: /Check again/ })).toHaveAttribute("data-disabled", "");
  await page.screenshot({ path: "e2e/screenshots/board-selection-menu.png", animations: "disabled" });
  await menu.getByRole("menuitem", { name: /Start/ }).click();
  await expect(page.getByRole("status").filter({ hasText: "Started 1 substep." })).toBeVisible();
  const acts = await page.evaluate(() => (window as unknown as { selectionActs: { ids: string[]; action: { kind: string } }[] }).selectionActs);
  expect(acts[0]!.ids.length).toBe(2);
  expect(acts[0]!.action.kind).toBe("start");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("toolbar", { name: "Selected substeps" })).toHaveCount(0);
});

test("Shift-drag on the graph's background selects the tiles it covers", async ({ page }) => {
  await page.goto("/");
  const view = page.locator(".cursor-grab").first();
  const box = (await view.boundingBox())!;
  await page.keyboard.down("Shift");
  await page.mouse.move(box.x + 4, box.y + 4);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 6, box.y + 120, { steps: 6 });
  await page.mouse.up();
  await page.keyboard.up("Shift");
  await expect(page.getByRole("toolbar", { name: "Selected substeps" })).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots/board-graph-box-select.png", animations: "disabled" });
});

test("both side panels can be dragged wider or narrower and remember their widths", async ({ page }) => {
  await page.goto("/");
  const leftAside = page.locator("aside").first();
  const rightAside = page.locator("aside").last();
  const leftHandle = page.getByRole("separator", { name: "Workflow panel width" });
  const rightHandle = page.getByRole("separator", { name: "Project chat width" });

  const leftBefore = (await leftAside.boundingBox())!.width;
  const rightBefore = (await rightAside.boundingBox())!.width;

  // Drag left sidebar wider (+80px right)
  const lb = (await leftHandle.boundingBox())!;
  await page.mouse.move(lb.x + lb.width / 2, lb.y + lb.height / 2);
  await page.mouse.down();
  await page.mouse.move(lb.x + lb.width / 2 + 80, lb.y + lb.height / 2, { steps: 4 });
  await page.mouse.up();
  const leftWider = Math.round((await leftAside.boundingBox())!.width);
  expect(leftWider).toBeGreaterThan(leftBefore + 60);

  // Drag right sidebar wider (-100px left)
  const rb = (await rightHandle.boundingBox())!;
  await page.mouse.move(rb.x + rb.width / 2, rb.y + rb.height / 2);
  await page.mouse.down();
  await page.mouse.move(rb.x + rb.width / 2 - 100, rb.y + rb.height / 2, { steps: 4 });
  await page.mouse.up();
  const rightWider = Math.round((await rightAside.boundingBox())!.width);
  expect(rightWider).toBeGreaterThan(rightBefore + 80);

  // Drag right sidebar narrower (+180px right)
  const rb2 = (await rightHandle.boundingBox())!;
  await page.mouse.move(rb2.x + rb2.width / 2, rb2.y + rb2.height / 2);
  await page.mouse.down();
  await page.mouse.move(rb2.x + rb2.width / 2 + 180, rb2.y + rb2.height / 2, { steps: 4 });
  await page.mouse.up();
  const rightNarrower = Math.round((await rightAside.boundingBox())!.width);
  expect(rightNarrower).toBeLessThan(rightBefore - 50);

  // Both resized widths persist across reload
  await page.reload();
  await expect.poll(async () => Math.round((await leftAside.boundingBox())!.width)).toBe(leftWider);
  await expect.poll(async () => Math.round((await rightAside.boundingBox())!.width)).toBe(rightNarrower);

  // Double-clicking resets each panel to its default width
  await leftHandle.dblclick();
  await rightHandle.dblclick();
  await expect.poll(async () => Math.round((await leftAside.boundingBox())!.width)).toBe(Math.round(leftBefore));
  await expect.poll(async () => Math.round((await rightAside.boundingBox())!.width)).toBe(Math.round(rightBefore));
});

test("working graph tiles stay absolutely positioned and done steps show token counts", async ({ page }) => {
  await page.goto("/");
  const workingTile = page.locator("button[data-substep].working").first();
  await expect(workingTile).toHaveCSS("position", "absolute");
  await expect(board(page).getByText("1.4M tok").first()).toBeVisible();
});
