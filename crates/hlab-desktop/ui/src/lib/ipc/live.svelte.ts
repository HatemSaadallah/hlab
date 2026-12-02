// Data that follows the workspace. A `Live` loads once when created and again whenever
// the Rust side announces a change, so a screen never polls and never shows stale state.
// Create it during component setup (it uses `$effect`).
import { events } from "./bindings";

/** What every command returns (the bindings' `typedError` shape). */
export type Result<T, E = string> = { status: "ok"; data: T } | { status: "error"; error: E };

type Listener = () => void;
const listeners = new Set<Listener>();
let listening = false;
let pending: ReturnType<typeof setTimeout> | undefined;

/** Bursts of changes (an agent streaming text) become one refresh per 60 ms. */
function announce() {
  if (pending !== undefined) return;
  pending = setTimeout(() => {
    pending = undefined;
    for (const listener of listeners) listener();
  }, 60);
}

/** Call `listener` after every change; returns the unsubscribe function. */
export function onChange(listener: Listener): () => void {
  listeners.add(listener);
  if (!listening) {
    listening = true;
    void events.changed.listen(announce);
  }
  return () => listeners.delete(listener);
}

export class Live<T> {
  data = $state<T | undefined>(undefined);
  error = $state<string | undefined>(undefined);
  loading = $state(true);
  #running = false;
  #again = false;

  constructor(private load: () => Promise<Result<T, string>>) {
    $effect(() => {
      void this.refresh();
      return onChange(() => void this.refresh());
    });
  }

  async refresh(): Promise<void> {
    if (this.#running) {
      this.#again = true;
      return;
    }
    this.#running = true;
    try {
      const result = await this.load();
      if (result.status === "ok") {
        this.data = result.data;
        this.error = undefined;
      } else {
        this.error = result.error;
      }
    } catch (err) {
      this.error = err instanceof Error ? err.message : String(err);
    } finally {
      this.loading = false;
      this.#running = false;
    }
    if (this.#again) {
      this.#again = false;
      await this.refresh();
    }
  }
}

/** Run a command for its effect; returns the error text, if any. */
export async function act(run: () => Promise<Result<unknown, string>>): Promise<string | undefined> {
  try {
    const result = await run();
    return result.status === "error" ? result.error : undefined;
  } catch (err) {
    return err instanceof Error ? err.message : String(err);
  }
}
