# Porting the studio to Tauri 2 + Svelte 5

The GPUI studio (`crates/rlab-studio`) is being replaced by `crates/rlab-desktop`: a Tauri 2
window whose screens are Svelte 5 + TypeScript. The logic crates (`rlab-core`, `rlab-app`)
stay. The GPUI studio keeps building until the new app does everything in
`docs/ui-inventory.md`; then it is removed. Do not edit `crates/rlab-studio`.

## How it fits together

```
crates/rlab-desktop/
  src/engine.rs          the workspace's own thread: jobs, wake-ups, 1 s tick, `changed` event
  src/commands/<area>.rs one module per area: view models + #[tauri::command]s
  src/commands/mod.rs    registers every command (your area's block only)
  ui/src/lib/<area>/     the area's Svelte components and pure TS helpers (+ *.test.ts)
  ui/src/lib/ui/         shared components (Button, Badge, Panel, StatusDot, EmptyState,
                         Skeleton, Tooltip) and tones; add new shared ones as new files
  ui/src/lib/ipc/        bindings.ts (generated, never edit) and live.svelte.ts
  ui/src/mocks/areas/    <area>.ts: fake command handlers for browser tests
  ui/e2e/<area>.spec.ts  Playwright tests against the fake data, with screenshots
```

- **Data flow.** The `Workspace` lives on one thread (`engine.rs`). A command sends it a
  closure with `engine.call(|ws| …).await` and gets the result. After every job, agent
  output or changing tick the engine emits `changed`, and every `Live` on screen fetches
  again (`new Live(() => commands.x())`). Screens never poll.
- **Slow work never runs on the engine thread.** ssh, git over the network, reading a
  cluster, CLI sign-in: do it in the command on `tauri::async_runtime::spawn_blocking`,
  touching the workspace only for quick reads before and after. A blocked engine freezes
  every screen.
- **View models** are plain structs for one screen: `#[derive(Serialize, specta::Type)]`,
  `#[serde(rename_all = "camelCase")]`, enums `#[serde(rename_all = "kebab-case")]`. Map
  core enums with an exhaustive `match` (see `shell.rs`) so a new core variant fails to
  compile here. No `u64`/`i64`/`usize` fields (TypeScript numbers cannot hold them): use
  `u32` or `f64`. Times are Unix seconds as `f64`, formatted on the screen.
- **Commands** return `Result<T, String>`; the string is shown to the researcher, so it
  says what went wrong in their words. Arguments arrive camelCase in TS
  (`commands.selectCard(cardId)`).
- **Bindings.** `cargo test -p rlab-desktop` regenerates `ui/src/lib/ipc/bindings.ts` and
  fails once when they changed ("commit it"); run it again and it passes.
- **Logic.** Rules that decide behaviour (which message to send, what a status means,
  validation, settings saves) go in Rust, not Svelte: in `rlab-app` when the workspace or
  another frontend needs them, otherwise in your command module. `docs/ui-inventory.md`
  §34 lists the logic that lives in the GPUI crate today; port your area's items into
  Rust, with tests. Svelte only shows data and calls commands.

## Your area

Each area owns its Rust module, its `ui/src/lib/<area>/` folder, its mock file and its e2e
spec. It may add commands to rlab-app or rlab-core when needed (small, tested, and without
changing behaviour the GPUI studio relies on). Outside its own files an area may only:
- add its commands in its block of `src/commands/mod.rs`;
- add new files to `ui/src/lib/ui/` (never change existing shared components; ask for a
  change in your final report instead);
- add npm packages or Cargo features it needs (say so in the report).

The window layout (`App.svelte`, `inspector/Inspector.svelte`, `shell/ui.svelte.ts`) is
fixed: your component goes in the slot already there. Window-wide UI state (open tab,
settings open, chat open) is in `shell/ui.svelte.ts`.

## Design

The goal is an app that looks better and is easier to use than the GPUI studio, not a
copy of it. Use the tokens in `ui/src/app.css` through Tailwind names only (`bg-surface`,
`text-muted`, `border-line`, `bg-accent/15`, `text-danger`…); never raw colours, so dark
and light both work. Icons: `@lucide/svelte`. Primitives (dialogs, popovers, menus, tabs,
tooltips, selects): `bits-ui`. Charts: `uplot`.

- Say things in plain language: "Independent check #1 failed: 2 findings", not
  `checker #1 failed`; never show internal names (`mcp__rlab__update_eta`) or Debug output.
- Every async view has loading (Skeleton), empty (EmptyState with a next step) and error
  states. Destructive actions confirm. Long text truncates with the full text on hover.
- Keyboard: Enter submits single-line inputs, Ctrl+Enter multi-line ones, Escape closes
  popovers and dialogs. Focus is visible.
- Numbers use `tabular-nums`; times show relative ("4 min ago") with the exact time on
  hover; sizes and durations are human ("1.2 GB", "3 h 20 min").
- Dense but calm: 13–13.5 px text, 12 px secondary, generous line height, cards with
  `rounded-panel border border-line bg-surface`.

## Testing (all must pass before you report)

```
cargo test -p rlab-desktop            # twice if the bindings changed
cargo clippy -p rlab-desktop --all-targets -- -D warnings
cd crates/rlab-desktop/ui
npm run check                         # svelte-check, zero warnings
npm test                              # vitest: your pure TS helpers
E2E_PORT=<your port> npx playwright test e2e/<area>.spec.ts
```

- Rust: unit-test every view-model builder and every rule you port, against real
  `rlab-core` types (temp projects via `tempfile`), not mocks.
- Playwright runs the screens with your fake handlers (`npm run dev:mock`). Write tests
  for the main flows, and save screenshots of each state to
  `ui/e2e/screenshots/<area>-<state>.png` (dark; add light for one key screen).
- Build with `CARGO_INCREMENTAL=0`. The disk is small: do not create other target dirs.

## Never

- Never open the researcher's real project (`/data/neuroscience-project`) in the app or
  with `Workspace::open`: its tick starts agents and checks. Use a temp project.
- Never run the app on the real screen. Use the fake-data browser tests; the integrator
  runs the real window in a nested display.
- Never open credential files yourself (`~/.claude*`, `~/.codex/auth.json`, `~/.gemini`,
  tokens). Ported code may keep reading them at run time exactly as the studio does.
- No AI or assistant mentions in code, comments or commits.
