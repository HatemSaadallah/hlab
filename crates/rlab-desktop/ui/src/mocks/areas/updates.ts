// Fake update commands. `?updates=<scenario>` picks the starting state; the default is
// up to date, so other areas' screens show no badge:
//   available   0.4.0 found on an AppImage, not downloaded yet
//   waiting     0.4.0 downloaded; two agents working, so it waits
//   downloading 0.4.0 at 62%
//   package     a .deb install: 0.4.0 downloaded, Install asks for the password
//   manual      the password prompt was closed: the command to paste instead
//   installed   0.4.0 installed, restart to use it
//   updated     this start is the new version: "Updated to 0.3.0"
//   portable    the Windows .zip: only a link to the download page
//   failed      the last check could not reach the server
import type { UpdateView } from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";

const params = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const scenario = params.get("updates") ?? "none";
const now = Date.now() / 1000;

const notes = `## What's changed

- **Compute:** run counts per target and a *Run in progress* status.
- Failed checks now say what the checker found.
- The board keeps its scroll position when a substep finishes.

**Full changelog:** v0.3.0...v0.4.0`;

const release = { version: "0.4.0", notes, publishedAt: now - 2 * 86_400 };
const autoHow = "Assay downloads a new version in the background and installs it when no agent is working, or when you quit.";

const view: UpdateView = {
  currentVersion: "0.3.0",
  installKind: "Linux AppImage",
  how: autoHow,
  check: true,
  installAutomatically: true,
  prefsProblem: null,
  phase: "up-to-date",
  checkedAt: now - 4 * 60,
  release: null,
  progress: null,
  badge: null,
  canCheck: true,
  action: null,
  waiting: null,
  manual: null,
  error: null,
  releasePage: "https://github.com/HatemSaadallah/rlab/releases/latest",
  justUpdated: null,
};

const update = { label: "Update to 0.4.0", done: false };
const install = { action: "install" as const, label: "Install now", blocked: null };
const password = { action: "install-with-password" as const, label: "Install (asks for your password)", blocked: null };
const deb = "/home/researcher/.cache/io.github.hatemsaadallah.rlab/updates/0.4.0/rlab_0.4.0_amd64.deb";

const scenarios: Record<string, Partial<UpdateView>> = {
  none: {},
  available: { phase: "available", release, badge: update, action: install },
  waiting: {
    phase: "ready",
    release,
    badge: update,
    action: { ...install, blocked: "Installs when the 2 working agents finish, or when you quit." },
    canCheck: false,
    waiting: "Installs when the 2 working agents finish, or when you quit.",
  },
  downloading: { phase: "downloading", release, badge: update, progress: 0.62, canCheck: false },
  package: {
    installKind: "Debian or Ubuntu package (.deb)",
    how: "Assay downloads the new package in the background; installing it asks for your password, so it waits for you to click Install.",
    phase: "ready",
    release,
    badge: update,
    canCheck: false,
    action: password,
    waiting: "Downloaded. Installing asks for your password, so it waits for you.",
  },
  manual: {
    installKind: "Debian or Ubuntu package (.deb)",
    phase: "manual",
    release,
    badge: update,
    canCheck: false,
    action: { ...password, label: "Try again" },
    manual: { command: `sudo apt install ${deb}`, file: deb, reason: "The password prompt was closed or refused, so nothing was installed." },
  },
  installed: {
    installKind: "macOS app",
    phase: "installed",
    release,
    badge: { label: "Restart to update", done: false },
    canCheck: false,
    action: { action: "restart", label: "Restart rlab", blocked: "An agent is working. Restart once it finishes; the update is already installed." },
  },
  updated: { justUpdated: "0.3.0", badge: { label: "Updated to 0.3.0", done: true } },
  portable: {
    installKind: "Windows, from the .zip",
    how: "Assay tells you about new versions and links to the download page; it cannot replace this copy itself.",
    phase: "available",
    release,
    badge: update,
    action: { action: "open-page", label: "Open the download page", blocked: null },
  },
  failed: { phase: "failed", error: "Assay could not reach the update server: connection timed out." },
};
Object.assign(view, scenarios[scenario] ?? {});

function finishInstall() {
  Object.assign(view, {
    phase: "installed",
    canCheck: false,
    waiting: null,
    manual: null,
    badge: { label: "Restart to update", done: false },
    action: { action: "restart", label: "Restart rlab", blocked: null },
  });
  changed();
}

export const handlers: Record<string, Handler> = {
  update_status: () => structuredClone(view),
  update_check_now: () => {
    view.phase = "checking";
    changed();
    setTimeout(() => {
      Object.assign(view, { phase: "up-to-date", checkedAt: Date.now() / 1000, error: null });
      changed();
    }, 400);
    return null;
  },
  update_install: () => {
    if (view.action?.action === "install-with-password") {
      Object.assign(view, {
        phase: "manual",
        action: { ...password, label: "Try again" },
        manual: { command: `sudo apt install ${deb}`, file: deb, reason: "The password prompt was closed or refused, so nothing was installed." },
        waiting: null,
      });
      changed();
      return "Assay could not install the package itself; run the command shown.";
    }
    Object.assign(view, { phase: "installing", badge: { label: "Installing 0.4.0…", done: false }, action: null, waiting: null });
    changed();
    setTimeout(finishInstall, 300);
    return "Assay 0.4.0 is installed. Restart Assay to use it.";
  },
  update_restart: () => null,
  update_save_prefs: ({ check, installAutomatically }) => {
    view.check = check as boolean;
    view.installAutomatically = installAutomatically as boolean;
    changed();
    return null;
  },
  update_dismiss: () => {
    Object.assign(view, { justUpdated: null, badge: null });
    changed();
    return null;
  },
};
