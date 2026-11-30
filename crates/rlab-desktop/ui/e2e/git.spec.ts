import { expect, test, type Page } from "@playwright/test";

async function shot(page: Page, name: string) {
  // Let finite transitions (slide, theme switch, toggle) finish without waiting on spinners.
  await page.evaluate(async () => {
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const finite = document
      .getAnimations()
      .filter((anim) => anim.effect?.getComputedTiming().iterations !== Infinity);
    await Promise.all(finite.map((anim) => anim.finished.catch(() => {})));
  });
  await page.screenshot({ path: `e2e/screenshots/git-${name}.png` });
}

async function openGit(page: Page, scenario?: string) {
  await page.goto(scenario ? `/?git=${scenario}` : "/");
  await page.getByRole("tab", { name: "Git" }).click();
}

/** What the fake opener and clipboard were asked to do. */
function pluginCalls(page: Page) {
  return page.evaluate(() => (window as unknown as { __gitMock: { opened: string[]; copied: string[] } }).__gitMock);
}

async function scrollTab(page: Page, to: "top" | "bottom") {
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.getByRole("tabpanel").evaluate((panel, where) => panel.scrollTo(0, where === "top" ? 0 : panel.scrollHeight), to);
}

const row = (page: Page, path: string) => page.locator(`[data-path="${path}"]`);

test("a connected repository shows its remote, branch, sync state and changes", async ({ page }) => {
  await openGit(page);
  const repository = page.getByRole("region", { name: "Repository" });
  await expect(repository.getByRole("heading", { name: "hatem-lab/lpl-convnet" })).toBeVisible();
  await expect(repository.getByText("main", { exact: true })).toBeVisible();
  await expect(repository.getByText("2 commits here and 1 commit on the remote")).toBeVisible();
  await expect(page.getByRole("button", { name: "Commit 1 staged" })).toBeVisible();
  await shot(page, "repository");
  await scrollTab(page, "bottom");
  await expect(page.getByText("Add the LPL ConvNet with the decorrelation term")).toBeVisible();
  await expect(page.getByText("3 h ago")).toBeVisible();
  await shot(page, "account-and-history");
  await page.getByRole("button", { name: "Use light theme" }).click();
  await scrollTab(page, "top");
  await shot(page, "repository-light");
});

test("with room to spare, the account and history get a column of their own", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await openGit(page);
  await expect(page.getByText("Recent commits")).toBeVisible();
  await shot(page, "wide");
});

test("a change opens its coloured diff, and the arrow keys move between changes", async ({ page }) => {
  await openGit(page);
  await row(page, "src/model/lpl_layer.py").click();
  const diff = page.getByRole("region", { name: "Changes to src/model/lpl_layer.py" });
  await expect(diff.getByText("decorrelation = self.decorrelation(z, eps=1e-4)")).toBeVisible();
  await expect(diff.getByText("+7")).toBeVisible();
  await expect(diff.getByText("−2")).toBeVisible();
  await shot(page, "diff");
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("region", { name: "Changes to src/train.py" })).toBeVisible();
  await expect(row(page, "src/train.py")).toBeFocused();
  await row(page, "notebooks/layer_probe.ipynb").click();
  await expect(page.getByText("This new file is 2.4 MB, too large to show here.")).toBeVisible();
});

test("staging and unstaging changes what Commit takes", async ({ page }) => {
  await openGit(page);
  await row(page, "src/model/lpl_layer.py").hover();
  await page.getByRole("button", { name: "Stage src/model/lpl_layer.py" }).click();
  await expect(page.getByRole("button", { name: "Commit 2 staged" })).toBeVisible();
  await page.getByRole("button", { name: "Unstage src/train.py" }).click();
  await page.getByRole("button", { name: "Unstage src/model/lpl_layer.py" }).click();
  await expect(page.getByRole("button", { name: "Commit all 5 + 3 Assay records" })).toBeVisible();
  await page.getByRole("button", { name: "Stage all" }).click();
  await expect(page.getByRole("button", { name: "Commit 5 staged" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Unstage all" })).toBeVisible();
});

test("Ctrl+Enter commits the message, and an empty message is caught first", async ({ page }) => {
  await openGit(page);
  await page.getByRole("button", { name: "Commit 1 staged" }).click();
  await expect(page.getByText("Write a commit message first.")).toBeVisible();
  await shot(page, "commit-empty");
  const message = page.getByRole("textbox", { name: "Commit message" });
  await expect(message).toBeFocused();
  await message.fill("Train with the decorrelation term on");
  await message.press("Control+Enter");
  await expect(page.getByRole("status").getByText("Committed e41c2a9.")).toBeVisible();
  await expect(message).toHaveValue("");
  await expect(page.getByRole("button", { name: "Commit all 4 + 3 Assay records" })).toBeVisible();
  await expect(page.getByText("Train with the decorrelation term on")).toBeVisible();
});

test("Ctrl+Shift+Enter commits and syncs, showing the work while it runs", async ({ page }) => {
  await openGit(page);
  const message = page.getByRole("textbox", { name: "Commit message" });
  await message.fill("Probe every layer");
  await message.press("Control+Shift+Enter");
  await expect(page.getByText("Committing and syncing…")).toBeVisible();
  await expect(page.getByText("Committed e41c2a9 and synced with the remote.")).toBeVisible();
  await expect(page.getByRole("region", { name: "Repository" }).getByText("not in both places")).toHaveCount(0);
});

test("discarding asks first, and Keep leaves the file alone", async ({ page }) => {
  await openGit(page);
  await row(page, "configs/stl10_probe.yaml").hover();
  await page.getByRole("button", { name: "Discard changes to configs/stl10_probe.yaml" }).click();
  const dialog = page.getByRole("alertdialog");
  await expect(dialog.getByText("Delete this new file?")).toBeVisible();
  await shot(page, "discard");
  await dialog.getByRole("button", { name: "Keep" }).click();
  await expect(row(page, "configs/stl10_probe.yaml")).toBeVisible();
  await row(page, "configs/stl10_probe.yaml").hover();
  await page.getByRole("button", { name: "Discard changes to configs/stl10_probe.yaml" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Delete file" }).click();
  await expect(row(page, "configs/stl10_probe.yaml")).toHaveCount(0);
  await expect(page.getByText("Deleted configs/stl10_probe.yaml.")).toBeVisible();
});

test("Sync shows that it is running, then that it is done", async ({ page }) => {
  await openGit(page);
  await page.getByRole("button", { name: "Sync", exact: true }).click();
  await expect(page.getByText("Syncing with the remote…")).toBeVisible();
  await expect(page.getByRole("button", { name: "Commit 1 staged" })).toBeDisabled();
  await shot(page, "syncing");
  await expect(page.getByText("Synced with the remote.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Commit 1 staged" })).toBeEnabled();
});

test("the menu pulls, copies, changes and removes the remote", async ({ page }) => {
  await openGit(page);
  const more = page.getByRole("button", { name: "More git actions" });
  await more.click();
  await shot(page, "menu");
  await page.getByRole("menuitem", { name: "Copy remote URL" }).click();
  expect((await pluginCalls(page)).copied).toContain("git@github.com:hatem-lab/lpl-convnet.git");
  await more.click();
  await page.getByRole("menuitem", { name: "Pull" }).click();
  await expect(page.getByText("Pulled 1 commit.")).toBeVisible();
  await more.click();
  await page.getByRole("menuitem", { name: "Change remote…" }).click();
  const url = page.getByRole("textbox", { name: "Remote URL" });
  await url.fill("git@github.com:hatem-lab/lpl-convnet-v2.git");
  await url.press("Enter");
  await expect(page.getByRole("heading", { name: "hatem-lab/lpl-convnet-v2" })).toBeVisible();
  await more.click();
  await page.getByRole("menuitem", { name: "Remove remote…" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Remove remote" }).click();
  await expect(page.getByText("This project is only on this computer")).toBeVisible();
});

test("publishing needs a valid name and a GitHub sign-in", async ({ page }) => {
  await openGit(page, "unpublished");
  await page.getByRole("button", { name: "Publish to GitHub" }).click();
  const name = page.getByRole("textbox", { name: "Repository name" });
  await expect(name).toHaveValue("neuroscience-project");
  await expect(page.getByRole("button", { name: "Publish", exact: true })).toBeDisabled();
  await shot(page, "publish-signed-out");
  await name.fill("my project");
  await expect(page.getByText("spaces cannot be in a repository name")).toBeVisible();
  await name.fill("lpl-reproduction");
  await page.getByRole("button", { name: "Sign in to GitHub" }).click();
  await expect(page.getByText("B4F2-91KD")).toBeVisible();
  await scrollTab(page, "bottom");
  await shot(page, "sign-in");
  expect((await pluginCalls(page)).opened).toContain("https://github.com/login/device");
  await expect(page.getByText("Signed in to GitHub as hatem-lab.")).toBeVisible({ timeout: 5000 });
  await scrollTab(page, "top");
  await page.getByRole("radio", { name: "Public" }).click();
  await expect(page.getByText("Anyone on the internet will be able to see it.")).toBeVisible();
  await shot(page, "publish");
  await name.press("Enter");
  await expect(page.getByText("Publishing to GitHub…")).toBeVisible();
  await expect(page.getByRole("heading", { name: "hatem-lab/lpl-reproduction" })).toBeVisible();
});

test("an existing repository is connected from the list", async ({ page }) => {
  await openGit(page, "unpublished");
  await page.getByRole("button", { name: "Connect an existing repository" }).click();
  await expect(page.getByRole("button", { name: /hatem-lab\/thesis-notes/ })).toBeVisible();
  await page.getByRole("textbox", { name: "Find a repository" }).fill("probe");
  await expect(page.getByRole("button", { name: /thesis-notes/ })).toHaveCount(0);
  await page.getByRole("textbox", { name: "Find a repository" }).fill("");
  await shot(page, "connect");
  await page.getByRole("button", { name: /hatem-lab\/thesis-notes/ }).click();
  await expect(page.getByRole("heading", { name: "hatem-lab/thesis-notes" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Publish branch" })).toBeVisible();
});

test("a folder that is not a repository can start one", async ({ page }) => {
  await openGit(page, "not-a-repo");
  await expect(page.getByText("This project is not in a git repository yet")).toBeVisible();
  await shot(page, "not-a-repo");
  await page.getByRole("button", { name: "Start tracking it with git" }).click();
  await expect(page.getByText("Started a git repository.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Commit all 2" })).toBeVisible();
});

test("a repository with no commits yet asks for one before publishing", async ({ page }) => {
  await openGit(page, "not-a-repo");
  await page.getByRole("button", { name: "Start tracking it with git" }).click();
  await page.getByRole("button", { name: "Publish to GitHub" }).click();
  await expect(page.getByText("Commit your files first: publishing pushes the branch, and it has no commits yet.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Publish", exact: true })).toBeDisabled();
  await shot(page, "publish-no-commits");
});

test("discarding a staged new file or a rename says what really happens", async ({ page }) => {
  await openGit(page, "staged-new");
  await row(page, "notes/plan.md").hover();
  await page.getByRole("button", { name: "Discard changes to notes/plan.md" }).click();
  let dialog = page.getByRole("alertdialog");
  await expect(dialog.getByText("Delete this new file?")).toBeVisible();
  await expect(dialog.getByText("notes/plan.md is staged but has never been committed.", { exact: false })).toBeVisible();
  await shot(page, "discard-staged-new");
  await dialog.getByRole("button", { name: "Delete file" }).click();
  await expect(page.getByText("Deleted notes/plan.md.")).toBeVisible();
  await row(page, "src/probe.py").hover();
  await page.getByRole("button", { name: "Discard changes to src/probe.py" }).click();
  dialog = page.getByRole("alertdialog");
  await expect(dialog.getByText("Undo this rename?")).toBeVisible();
  await expect(dialog.getByText("src/probe.py goes back to being src/eval_probe.py", { exact: false })).toBeVisible();
  await dialog.getByRole("button", { name: "Undo rename" }).click();
  await expect(page.getByText("Undid the rename: src/eval_probe.py is back.")).toBeVisible();
});

test("when only Assay's records changed there is nothing of yours to commit", async ({ page }) => {
  await openGit(page, "records-only");
  await expect(page.getByText("Nothing to commit. Your work is all in git.")).toBeVisible();
  await expect(page.getByText("Only Assay's records changed; Assay commits them as substeps finish.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Commit", exact: true })).toBeDisabled();
  await shot(page, "records-only");
});

test("a refresh that fails says so above what was last read", async ({ page }) => {
  await openGit(page);
  await expect(row(page, "src/model/lpl_layer.py")).toBeVisible();
  await page.evaluate(() => {
    (window as unknown as { __gitMock: { failOverview: boolean } }).__gitMock.failOverview = true;
  });
  await row(page, "src/model/lpl_layer.py").hover();
  await page.getByRole("button", { name: "Stage src/model/lpl_layer.py" }).click();
  await expect(page.getByRole("alert").getByText("Could not refresh, so this may be out of date", { exact: false })).toBeVisible();
  await expect(row(page, "src/model/lpl_layer.py")).toBeVisible();
  await shot(page, "refresh-failed");
});

test("signing in shows a code to copy, and can be cancelled", async ({ page }) => {
  await openGit(page, "signed-out");
  await page.getByRole("button", { name: "Sign in with the browser" }).click();
  await expect(page.getByText("Enter this code on the GitHub page that just opened:")).toBeVisible();
  await page.getByRole("button", { name: "Copy code" }).click();
  await expect(page.getByRole("button", { name: "Copied" })).toBeVisible();
  expect((await pluginCalls(page)).copied).toContain("B4F2-91KD");
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByText("Sign-in cancelled.")).toBeVisible();
  await expect(page.getByText("Not signed in to GitHub")).toBeVisible();
});

test("signing out goes back to the sign-in button", async ({ page }) => {
  await openGit(page);
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByText("Signed out of GitHub (hatem-lab).")).toBeVisible();
  await expect(page.getByRole("button", { name: "Sign in with the browser" })).toBeVisible();
});

test("without the GitHub CLI, the account card says how to get it", async ({ page }) => {
  await openGit(page, "no-cli");
  await expect(page.getByText("The GitHub CLI (gh) is not installed")).toBeVisible();
  await page.getByRole("button", { name: "How to install gh" }).click();
  expect((await pluginCalls(page)).opened).toContain("https://cli.github.com");
  await page.getByText("The GitHub CLI (gh) is not installed").scrollIntoViewIfNeeded();
  await shot(page, "no-cli");
});

test("automatic commit settings are saved when switched", async ({ page }) => {
  await openGit(page);
  const push = page.getByRole("switch", { name: "Push after each milestone commit" });
  await expect(push).toHaveAttribute("aria-checked", "false");
  await push.click();
  await expect(push).toHaveAttribute("aria-checked", "true");
  await expect(page.getByText("Git settings saved.")).toBeVisible();
});

test("Assay's records are folded away until asked for", async ({ page }) => {
  await openGit(page);
  await expect(row(page, "research/decision-log.md")).toHaveCount(0);
  await page.getByRole("button", { name: /Assay records/ }).click();
  await expect(row(page, "research/decision-log.md")).toBeVisible();
});

test("the lead can be asked to write the commit", async ({ page }) => {
  await openGit(page);
  await page.getByRole("button", { name: "Write the message with the lead" }).click();
  await expect(page.getByText("Asked the lead to write the commit; follow it in the project chat.")).toBeVisible();
});

test("a clean repository says there is nothing to commit", async ({ page }) => {
  await openGit(page, "clean");
  await expect(page.getByText("Nothing to commit. Your work is all in git.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Commit", exact: true })).toBeDisabled();
  await shot(page, "clean");
});
