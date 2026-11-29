// How the update badge and Settings → Updates word where an update stands. Rust decides
// what can happen (the action, why it waits, whether a check may start); these only lay
// the state out for reading.
import type { UpdateView } from "$lib/ipc/bindings";
import { ago } from "$lib/compute/format";

/** "Downloading… 42%", or without a number when the size is unknown. */
export function downloadText(progress: number | null): string {
  if (progress == null) return "Downloading…";
  return `Downloading… ${Math.round(Math.min(1, Math.max(0, progress)) * 100)}%`;
}

/** The status line beside "Check now". */
export function statusText(view: UpdateView, now: number): string {
  const checked = view.checkedAt == null ? "" : ` · checked ${ago(view.checkedAt, now)}`;
  const version = view.release?.version;
  switch (view.phase) {
    case "idle":
      return view.check ? "Not checked yet" : "Automatic checks are off";
    case "checking":
      return "Checking for updates…";
    case "up-to-date":
      return `Assay ${view.currentVersion} is the newest version${checked}`;
    case "available":
      return `Assay ${version} is available${checked}`;
    case "downloading":
      return `${downloadText(view.progress)} Assay ${version}`;
    case "ready":
      return `Assay ${version} is downloaded and ready to install`;
    case "installing":
      return `Installing Assay ${version}…`;
    case "installed":
      return `Assay ${version} is installed. Restart Assay to use it.`;
    case "manual":
      return `Assay ${version} is downloaded; install it with the command below`;
    case "failed":
      return version ? `Assay ${version} is available, but the last step failed` : `The last check failed${checked}`;
  }
}
