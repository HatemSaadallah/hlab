// One quick edit from a footer popover at a time: what is saving, what went wrong, and
// a short "Saved" once it worked. `after` refreshes what shows the result.
import { act, type Result } from "$lib/ipc/live.svelte";

export class Edit {
  busy = $state(false);
  error = $state<string | undefined>(undefined);
  saved = $state(false);

  constructor(private after: () => void) {}

  async run(command: () => Promise<Result<unknown, string>>): Promise<void> {
    this.busy = true;
    this.saved = false;
    this.error = await act(command);
    this.busy = false;
    this.saved = this.error === undefined;
    this.after();
  }
}
