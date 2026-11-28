// One clock for every live elapsed time and countdown on screen, so they tick together
// without asking the Rust side.
export const clock = $state({ now: Date.now() / 1000 });

setInterval(() => {
  clock.now = Date.now() / 1000;
}, 1000);
