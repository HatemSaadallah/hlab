import { emit } from "@tauri-apps/api/event";

let revision = 0;

/** What the engine does after a job: tell the screens to fetch again. */
export function changed() {
  revision += 1;
  void emit("changed", { revision });
}
