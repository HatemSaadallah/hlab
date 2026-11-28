// The time "checked 2 min ago" is measured against. It moves every 20 seconds while the
// Compute tab is open; nothing is fetched because of it.
export const clock = $state({ now: Date.now() / 1000 });

let users = 0;
let timer: ReturnType<typeof setInterval> | undefined;

/** Keep `clock.now` moving while at least one caller holds it; returns the release. */
export function holdClock(): () => void {
  users += 1;
  clock.now = Date.now() / 1000;
  timer ??= setInterval(() => (clock.now = Date.now() / 1000), 20_000);
  return () => {
    users -= 1;
    if (users === 0 && timer !== undefined) {
      clearInterval(timer);
      timer = undefined;
    }
  };
}
