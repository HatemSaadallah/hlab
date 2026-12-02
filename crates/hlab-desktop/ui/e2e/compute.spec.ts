import { expect, test, type Page } from "@playwright/test";

type Outside = { copied: string[]; opened: string[] };

async function openCompute(page: Page, query = "") {
  await page.goto(`/${query}`);
  await page.getByRole("tab", { name: "Compute" }).click();
  await expect(page.getByRole("listbox", { name: "Compute" })).toBeVisible();
}

async function outside(page: Page): Promise<Outside> {
  return page.evaluate(() => (window as unknown as { computeOutside: Outside }).computeOutside);
}

test("closed VPN blocks ssh, connects on demand, and shows full Slurm detail in dark and light themes", async ({ page }) => {
  await openCompute(page);
  const list = page.getByRole("listbox", { name: "Compute" });
  const detail = page.getByRole("region", { name: "Compute detail" });

  await list.getByRole("option", { name: /Hatem · hpc/ }).click();

  const vpn = detail.getByLabel("VPN");
  await expect(vpn).toContainText("Needs its GlobalProtect VPN, which is not connected");
  await expect(detail).toContainText("Connect the VPN to read hpc");
  await expect(detail.getByRole("button", { name: "Show files" })).toHaveCount(0);

  await vpn.getByRole("button", { name: "Copy command" }).click();
  await expect(detail).toContainText("Copied the VPN command");
  expect((await outside(page)).copied).toContain("globalprotect connect --portal vpn.example.edu");

  await page.screenshot({ path: "e2e/screenshots/compute-vpn-closed.png", animations: "disabled" });

  await vpn.getByRole("button", { name: "Connect VPN" }).click();
  await expect(vpn).toContainText("VPN connected");

  const capacity = detail.getByRole("region", { name: "Free capacity" });
  await expect(capacity).toContainText("5");
  await expect(capacity).toContainText("free of 22");
  await expect(capacity).toContainText("3g.40gb");
  await expect(capacity).toContainText("4g.40gb");
  await expect(capacity).toContainText("7g.80gb");
  await expect(capacity).toContainText("waiting for free GPUs or CPUs");

  await expect(detail).toContainText("QoS stud");
  await expect(detail).toContainText("0.059");
  await expect(detail).toContainText("Recent use lowers this account's priority");
  await expect(detail).toContainText("gnode01");
  await expect(detail).toContainText("mixed+drain");
  await expect(detail).toContainText("/mnt/beegfsstudents");
  await expect(detail).toContainText("3.1 GB");

  await page.screenshot({ path: "e2e/screenshots/compute-slurm-dark.png", animations: "disabled" });

  // Scroll down to verify Limits, Your jobs, Nodes, and Storage visually.
  await detail.getByRole("heading", { name: "Nodes" }).scrollIntoViewIfNeeded();
  await page.screenshot({ path: "e2e/screenshots/compute-slurm-lower.png", animations: "disabled" });
  await detail.evaluate((el) => el.scrollTo(0, 0));

  // Switch to light theme via the top-bar button and verify crisp rendering.
  await page.getByRole("button", { name: "Use light theme" }).click();
  await page.screenshot({ path: "e2e/screenshots/compute-slurm-light.png", animations: "disabled" });
  await page.getByRole("button", { name: "Use dark theme" }).click();

  // Expand recent jobs.
  await detail.getByRole("button", { name: /Recent \(3\)/ }).click();
  await expect(detail).toContainText("r0009-lpl-convnet-implementation-r2");
  await expect(detail).toContainText("Completed");

  // Cancel job requires confirmation: keep first, then confirm.
  await detail.getByRole("button", { name: "Cancel job 797405" }).click();
  const dialog = page.getByRole("alertdialog");
  await expect(dialog).toContainText("Cancel job 797405?");
  await dialog.getByRole("button", { name: "Keep it" }).click();
  await expect(dialog).toBeHidden();
  await expect(detail).toContainText("797405");

  await detail.getByRole("button", { name: "Cancel job 797405" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Cancel job" }).click();
  await expect(page.getByRole("alertdialog")).toBeHidden();
  await expect(detail).toContainText("Cancelled job 797405.");
  await expect(detail).toContainText("No jobs running or waiting.");

  // Switch to sibling account on the same cluster.
  await detail.getByRole("button", { name: /Lab account/ }).click();
  await expect(list.getByRole("option", { selected: true })).toContainText("Lab account · hpc-lab");
});

test("clicking a job's card link opens the Playbook tab", async ({ page }) => {
  await openCompute(page);
  await page.getByRole("listbox", { name: "Compute" }).getByRole("option", { name: /Hatem · hpc/ }).click();
  await page.getByRole("button", { name: "Connect VPN" }).click();
  const cardLink = page.getByRole("region", { name: "Compute detail" }).getByRole("button", { name: "Smoke run and VRAM/time budget" });
  await expect(cardLink).toBeVisible();
  await cardLink.click();
  await expect(page.getByRole("tab", { name: "Playbook" })).toHaveAttribute("aria-selected", "true");
});

test("SSH server detail, remote file browser with breadcrumbs and tail preview, and failed target", async ({ page }) => {
  await openCompute(page);
  const list = page.getByRole("listbox", { name: "Compute" });
  const detail = page.getByRole("region", { name: "Compute detail" });

  await expect(list.getByRole("option", { selected: true })).toContainText("Lab workstation · box");
  await expect(detail).toContainText("Reachable over SSH.");
  await expect(detail).toContainText("lab-box");

  await detail.getByRole("button", { name: "Copy SSH command" }).click();
  expect((await outside(page)).copied).toContain("ssh hatem@lab-box.local");

  await detail.getByRole("button", { name: "Show files" }).click();
  await expect(detail.getByRole("button", { name: /runs/ })).toBeVisible();
  await detail.getByRole("button", { name: /runs/ }).click();
  await expect(detail.getByRole("button", { name: /slurm-797405\.out/ })).toBeVisible();
  await detail.getByRole("button", { name: /slurm-797405\.out/ }).click();
  await expect(detail).toContainText("slurm-797405.out · last 40 lines");
  await expect(detail).toContainText("peak VRAM 31.8 GiB");

  await page.screenshot({ path: "e2e/screenshots/compute-files.png" });

  // Empty subfolder and breadcrumb back up.
  await detail.getByRole("button", { name: /r0010-smoke-run-and-vram-time-r3/ }).click();
  await expect(detail).toContainText("This folder is empty.");
  await detail.getByRole("navigation", { name: "Folder" }).getByRole("button", { name: "/scratch/hatem/hlab" }).click();
  await expect(detail.getByRole("button", { name: /setup\.sh/ })).toBeVisible();

  // Failed SSH target shows plain-language error and retry.
  await list.getByRole("option", { name: /old-box/ }).click();
  await expect(detail).toContainText("Could not read old-box");
  await expect(detail).toContainText("That SSH login's machine name is unknown");
  await expect(detail.getByRole("button", { name: "Try again" })).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots/compute-error.png" });
});

test("This computer, Kaggle, and Hugging Face views and keyboard list navigation", async ({ page }) => {
  await openCompute(page);
  const list = page.getByRole("listbox", { name: "Compute" });
  const detail = page.getByRole("region", { name: "Compute detail" });

  await list.getByRole("option", { name: /This computer/ }).click();
  await expect(detail).toContainText("NVIDIA GeForce RTX 4060 Laptop GPU");
  await expect(detail).toContainText("37%");
  await expect(detail).toContainText("54 °C");
  await expect(detail).toContainText("23 W");
  await expect(detail).toContainText("Memory and disk");
  await page.screenshot({ path: "e2e/screenshots/compute-local.png" });

  // ArrowDown moves to Kaggle.
  await page.keyboard.press("ArrowDown");
  await expect(list.getByRole("option", { selected: true })).toContainText("Kaggle");
  await expect(detail).toContainText("Signed in as hatemsaadallah");
  await expect(detail).toContainText("LPL ConvNet on STL-10");
  await expect(detail).toContainText("STL-10 preprocessed shards");
  await detail.getByRole("button", { name: /Open Kaggle settings/ }).click();
  expect((await outside(page)).opened).toContain("https://www.kaggle.com/settings");
  await page.screenshot({ path: "e2e/screenshots/compute-kaggle.png" });

  // ArrowDown moves to Hugging Face when focus is in the list.
  await list.getByRole("option", { selected: true }).focus();
  await page.keyboard.press("ArrowDown");
  await expect(list.getByRole("option", { selected: true })).toContainText("Hugging Face");
  await expect(detail).toContainText("Signed in as hatems");
  await expect(detail).toContainText("lpl-lab");
  await page.screenshot({ path: "e2e/screenshots/compute-huggingface.png" });
});

test("empty targets list, add form validation, test connection, edit, and remove", async ({ page }) => {
  await openCompute(page, "?compute=empty");
  const list = page.getByRole("listbox", { name: "Compute" });
  const detail = page.getByRole("region", { name: "Compute detail" });

  await expect(list).toContainText("No clusters or servers yet");
  await expect(list.getByRole("option", { selected: true })).toContainText("This computer");

  await page.getByRole("button", { name: "Add compute" }).first().click();
  const form = page.getByRole("form", { name: "Add compute" });
  await expect(form).toBeVisible();

  // Submitting empty shows validation error.
  await form.getByRole("button", { name: "Save" }).click();
  await expect(form.getByRole("alert")).toContainText("Give the target a short name");

  // Fill fields, choose GlobalProtect VPN and project scope, test connection.
  await form.getByLabel("Name").fill("gpu-node");
  await form.getByLabel("Label (optional)").fill("GPU box");
  await form.getByLabel("SSH login").fill("alice@gpu.lab.edu");
  await form.getByLabel("Partition").fill("a100");
  await form.getByRole("radiogroup", { name: "VPN" }).getByRole("radio", { name: "GlobalProtect" }).click();
  await form.getByLabel("Portal").fill("vpn.lab.edu");
  await form.getByRole("radiogroup", { name: "Save for" }).getByRole("radio", { name: /This project only/ }).click();

  await form.getByRole("button", { name: "Test connection" }).click();
  await expect(form).toContainText("Connected: gpu");

  await page.screenshot({ path: "e2e/screenshots/compute-form.png" });

  await form.getByRole("button", { name: "Save" }).click();
  await expect(detail).toContainText("Saved gpu-node for this project only.");
  await expect(list.getByRole("option", { name: /GPU box · gpu-node/ })).toHaveAttribute("aria-selected", "true");

  // Edit the newly added target.
  await detail.getByRole("button", { name: "Edit" }).click();
  const editForm = page.getByRole("form", { name: "Edit gpu-node" });
  await editForm.getByLabel("Label (optional)").fill("Updated GPU");
  await editForm.getByRole("button", { name: "Save" }).click();
  await expect(list.getByRole("option", { name: /Updated GPU · gpu-node/ })).toBeVisible();

  // Remove with confirmation.
  await detail.getByRole("button", { name: "Remove" }).click();
  const confirm = page.getByRole("alertdialog");
  await expect(confirm).toContainText("Remove gpu-node?");
  await confirm.getByRole("button", { name: "Remove" }).click();
  await expect(detail).toContainText("Removed gpu-node. Runs that used it keep their records.");
  await expect(list).toContainText("No clusters or servers yet");
});

test("after removing the shown target, the item shown instead is read", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("hlab.compute.selected", "target:old-box"));
  await openCompute(page);
  const list = page.getByRole("listbox", { name: "Compute" });
  const detail = page.getByRole("region", { name: "Compute detail" });
  await expect(detail).toContainText("Could not read old-box");
  await expect(list.getByRole("option", { name: /Lab workstation · box/ })).toContainText("Not read yet");

  await detail.getByRole("button", { name: "Remove" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Remove" }).click();
  await expect(list.getByRole("option", { name: /Lab workstation · box/ })).toHaveAttribute("aria-selected", "true");
  await expect(detail).toContainText("lab-box");
  await expect(detail).not.toContainText("Reading box over SSH…");
  await expect(list.getByRole("option", { name: /Lab workstation · box/ })).toContainText("Reachable");
});

test("Check again after connecting the VPN elsewhere reads the cluster", async ({ page }) => {
  await openCompute(page);
  const list = page.getByRole("listbox", { name: "Compute" });
  const detail = page.getByRole("region", { name: "Compute detail" });
  await list.getByRole("option", { name: /Hatem · hpc/ }).click();
  await expect(detail).toContainText("Connect the VPN to read hpc");

  await page.evaluate(() => (window as unknown as { computeWorld: { connectVpnElsewhere: () => void } }).computeWorld.connectVpnElsewhere());
  await detail.getByLabel("VPN").getByRole("button", { name: "Check again" }).click();
  await expect(detail.getByLabel("VPN")).toContainText("VPN connected");
  await expect(detail.getByRole("region", { name: "Free capacity" })).toContainText("free of 22");
  await expect(detail).not.toContainText("Connect the VPN to read hpc");
});

test("slow reads show loading skeletons", async ({ page }) => {
  await openCompute(page, "?compute=slow");
  const detail = page.getByRole("region", { name: "Compute detail" });
  await expect(detail).toContainText("Reading box over SSH…");
  await page.screenshot({ path: "e2e/screenshots/compute-loading.png" });
});

test("the tab and each machine count runs running (green) and waiting in the queue (yellow)", async ({ page }) => {
  await openCompute(page);
  const tab = page.getByRole("tab", { name: "Compute", exact: true });
  await expect(tab).toHaveAttribute("title", "3 runs running, 1 run waiting in the queue");
  await expect(tab.getByText("3", { exact: true })).toBeVisible();
  await expect(tab.getByText("1", { exact: true })).toBeVisible();
  const list = page.getByRole("listbox", { name: "Compute" });
  const hpc = list.getByRole("option", { name: /Hatem · hpc/ });
  await expect(hpc.getByRole("img", { name: "2 runs running, 1 run waiting in the queue" })).toBeVisible();
  await hpc.click();
  const runs = page.getByRole("region", { name: "Runs here" });
  await expect(runs).toContainText("Running · 2");
  await expect(runs).toContainText("Waiting in the queue · 1");
  await expect(runs).toContainText("Conv net baselines");
  await page.screenshot({ path: "e2e/screenshots/compute-runs-here.png", animations: "disabled" });
  await runs.getByRole("button", { name: "Conv net ablations" }).click();
  await expect(page.getByRole("tab", { name: "Playbook" })).toHaveAttribute("aria-selected", "true");
});

test("Hugging Face shows who pays, the spending rules, GPU prices and jobs with their cost", async ({ page }) => {
  await openCompute(page);
  await page.getByRole("listbox", { name: "Compute" }).getByRole("option", { name: /Hugging Face/ }).click();
  const detail = page.getByRole("region", { name: "Compute detail" });
  await expect(detail.getByText("Prepaid credits")).toBeVisible();
  await expect(detail.getByText("two-lab cannot pay")).toBeVisible();
  await expect(detail.getByRole("cell", { name: "Nvidia A100 - large" })).toBeVisible();
  await expect(detail.getByRole("cell", { name: "CPU Basic" })).toHaveCount(0);
  await expect(detail.getByText("lpl_shuffled-seed0-r12")).toBeVisible();
  await expect(detail.getByText("$1.20", { exact: true })).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots/compute-hugging-face.png", fullPage: true, animations: "disabled" });

  // Rules: stopping below the ask amount is refused; a valid change saves.
  await detail.getByLabel("Stop at, in dollars").fill("5");
  await detail.getByRole("button", { name: "Save rules" }).click();
  await expect(page.getByText("Stopping a run must come at or above")).toBeVisible();
  await detail.getByLabel("Stop at, in dollars").fill("30");
  await detail.getByRole("button", { name: "Save rules" }).click();
  await expect(page.getByText("Saved the spending rules.")).toBeVisible();

  // Cancel the running job.
  await detail.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByText("Cancelled the job.")).toBeVisible();
  await expect(detail.getByRole("button", { name: "Cancel" })).toHaveCount(0);
});
