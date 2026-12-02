// Inline validation: the Rust side checks what the researcher types, a moment after they
// stop typing. Create it during component setup (it uses `$effect`).
import type { Result } from "$lib/ipc/live.svelte";

export class Check<R> {
  result = $state<R>();
  #latest = 0;

  /** `input` is read inside the effect, so the check runs again when it changes. */
  constructor(input: () => unknown, run: () => Promise<Result<R, string>>, delayMs = 180) {
    $effect(() => {
      JSON.stringify(input());
      const ticket = ++this.#latest;
      const timer = setTimeout(async () => {
        const result = await run().catch(() => undefined);
        if (ticket === this.#latest && result?.status === "ok") this.result = result.data;
      }, delayMs);
      return () => clearTimeout(timer);
    });
  }
}
