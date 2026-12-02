# Changelog

What changed in each hlab release, in plain words. The release page and the in-app
update notes are taken from the section for that version.

## 0.5.0

### Renamed to hlab

- Everything is now **hlab**: the desktop app (`hlab-desktop`), CLI (`hlab`), Rust crates,
  project metadata folder (`.hlab/`), config (`hlab.toml`), LaTeX macros (`\hlabclaim`,
  `\hlabrun`, `\hlabtried`, `\hlabunsigned`), MCP tools (`mcp__hlab__*`), and packages.

### Windows support

- Fixed home directory resolution across the app and CLI on Windows (falling back to
  `USERPROFILE` / `HOMEDRIVE`+`HOMEPATH` when `HOME` is not set).
- Replaced `/dev/urandom` in run fingerprinting with cross-platform cryptographic randomness
  so `hlab runs`, `hlab claims export`, and `hlab package` work on Windows.
- Local runs and code gates on Windows now resolve Git Bash explicitly (avoiding the WSL
  `System32\bash.exe` stub), handle CRLF scripts (`SHELLOPTS=igncr`), track Windows PIDs,
  and cancel full process trees via `taskkill`.
- `hlab package` now writes `.tar.gz` archives in pure Rust (`tar` + `flate2`), avoiding
  Windows `bsdtar` path corruption.
- Added `scripts/install-windows.ps1` (with `-Uninstall`) to build and install `hlab` for
  the current user on Windows.

### Studio & workflow improvements

- Resizable side panels, fixed workflow graph arrow offsets, expandable chat tool rows,
  composer history, and per-step token counts.
- Claims can now cite all same-config runs and support frontmatter exclusion reasons.
- Automatic commits now happen only on major step milestones and keep `.hlab/` metadata and
  raw runs out of git.
- Compute tab can reach HPC targets directly when no VPN is needed on campus, and closes
  dead shared SSH connections instead of hanging.

## 0.4.1

0.4.0 was never published (its Windows build failed); everything below is new since 0.3.0.

### Fixes from running a real study

- Agents and planners on Codex can use hlab's own tools again. Newer Codex asked to
  approve each call and hlab's answer turned into "user rejected MCP tool call", so a
  workflow change could not be saved.
- "Reply in the chat" (was "Open the chat") puts the cursor in the message box, also when
  the chat is already open.
- A checker finding without a severity counts as major instead of making the whole answer
  unreadable; an answer hlab cannot read is kept beside the review.
- `hlab accept-run <card> <run> --reason "…"` accepts a run's changed files from the
  terminal (researcher only), the same as Accept in the Runs tab.

### Findings: from hypothesis to evidence

- New **Findings** tab: each hypothesis from the plan's table with where it stands, the
  experiments testing it (plan review, what was tried, the check, the second analyst) and
  every claim with its checks and sign-off.
- **Sign off claims** yourself after seeing what hlab checked; values you have not signed
  off print marked in `claims.tex`. Agents cannot sign.
- **Second analyst:** another model computes each claim from the raw runs without seeing
  the first analysis, and gives its own verdict per hypothesis.
- **Plan review before full runs** (Settings → Core checker): the checker reads the
  config, run script, budget and smoke run before compute is spent.
  hlab starts the review itself when an agent asks for a full run; the substep shows
  "Waiting for its plan review" and its agent is told the result, with no Continue loop.
- Claims now say how many configurations and runs were tried (`\hlabtried`).
- Fixed: a workflow substep's claims were never recomputed before its check, so one could
  pass with claims that did not hold. A `result.md` whose claims have no ids no longer
  breaks the claims export.
- Fixed: the checker was pointed at the old `research/cards` and `research/traces`
  folders instead of `.hlab/`.

### New
- **Automatic updates.** hlab checks for a new version at startup and every 6 hours and
  installs it when no agent is working (or when you quit): macOS app, Windows setup
  program, AppImage and `~/.local` installs update themselves; .deb, .rpm and Arch
  packages download in the background and install when you click Install. Settings has
  the switches and Check now. Every download is checked against hlab's signing key.
  Windows now installs with a new setup program: uninstall the old one first.
- **Change a working agent's model right away.** The Work menu asks whether a new model
  applies now or after the agent's turn. Claude switches from its next step without
  stopping; Codex and AGY stop the current step and carry on with the new model.
- **Cluster submission queue.** A run the cluster refuses only because your per-user job
  limit is reached waits to be submitted instead of failing; hlab submits it when a
  slot frees, and agents no longer report "blocked" over a full queue.
- **Stall warnings.** A substep queued for a session slot for more than 10 minutes, or
  whose working agent has reported nothing for 20 minutes, says so on its status card,
  with what to do about it.
- **Reproducibility package.** `hlab package --out study.tar.gz` bundles the tracked
  code, every run's records and outputs (without model weights or files over 20 MB), the
  checked claims as LaTeX and JSON, and a REPRODUCIBILITY.md written from the records:
  the commit, recorded GPUs, each run's fingerprint, each claim's state, and a checklist.
- **Claims into the write-up.** `hlab claims export --out claims.tex` writes every claim,
  checked again, as LaTeX macros: `\hlabclaim{card}{claim}` prints the value (with the
  decimals its tolerance warrants) and `\hlabrun{card}{claim}` its run; a claim that no
  longer holds prints "??". `--format json` gives the same as data.
- **Run fingerprints.** When hlab first sees a run finished, it records a keyed hash of
  the files the run wrote. A claim citing a run whose metrics, log or exit code changed
  afterwards is refused, the Runs tab flags the run, and only the researcher can accept
  the new files, with a reason that goes into the decision log.
- **Select several steps.** Ctrl-click (⌘ on macOS) adds a step, Shift-click selects a
  range in the list, Shift-drag on the graph selects the tiles a box covers. Right-click
  opens a menu (Start, Stop, Run on Claude / Codex / AGY, Check again, Open runs, Copy
  names) that counts what each item applies to; a bar under the list offers Start and
  Stop for the selection, and Esc clears it.
- **Resizable workflow graph.** Drag the bar under the graph (or use the arrow keys) to
  make it taller or shorter; double-click fits the whole graph. The height is kept.
- **Open files from the Timeline.** A file an agent wrote or read opens in VS Code,
  Cursor or the default app, or shows in its folder; the last choice becomes the
  default, and double-clicking a file's line uses it.
- **Runs on Hugging Face Jobs.** `hlab run --target hf --flavor <gpu> --max-hours <h>`
  syncs the project to a private storage bucket, runs the card's run.sh there and brings
  its log, metrics and exit code back. A hard job timeout keeps every run under the
  "stop at" amount, and a run that could cost more than the "ask above" amount needs the
  researcher's approval first.
- **Hugging Face compute.** The Compute tab's Hugging Face page shows your plan, whether
  jobs can be paid for and when the billing period ends, the GPUs Jobs offers with their
  hourly prices, and your jobs with what each has cost, with Cancel for running ones.
  Spending rules (default GPU, ask above an amount, stop at an amount) are saved there.
- **Per-step ETA.** Board rows and graph tiles show when each substep should be done;
  the substep header says how much work is left and where the estimate comes from.
- **Compute counts.** The Compute tab's name carries how many runs are running (green)
  and waiting in a Slurm queue (yellow); each machine shows its own counts, and selecting
  one lists those runs with a link to each substep.
- **Model in the message box.** The project chat and each substep's feed show the
  agent's backend and model next to Send, and let you change them there.
- **Skills per role.** Settings has a Skills tab: for each installed skill (superpowers
  and the project's own), a switch per agent role (lead, planner, substep agents,
  checker). Each backend's sessions get exactly their role's skills, as far as that
  backend allows (the tab notes the limits).
- **Fuller automatic commits.** A finished substep's commit now holds everything in its
  experiment folder (model weights and files over 20 MB stay out); substeps a revision
  drops, the workflow's and lead's records, and an approved revision's rule changes are
  committed too.

### Faster
- The window no longer keeps a CPU core busy: endless indicators (pulsing dots, spinners,
  the glow on working graph tiles) move at a few frames per second instead of 60, the
  glow no longer repaints the tile, and all motion pauses while the window is in the
  background.
- Runs on a cluster are looked at every 30 seconds instead of every 4, which also means
  far fewer ssh and rsync calls to the cluster.
- The app starts by loading about two thirds of its code; the other tabs, Settings and
  the plan overlay load the first time they open.

### Fixed
- An answer to a question whose agent had already ended its turn is no longer lost.
  Codex lets an agent ask and keep working, and cancels the open question when its turn
  ends; hlab now records the answer and sends it to the agent as a new message.
- **Starting a cluster run no longer overwrites the output of runs still going there.**
  hlab copied the project to the cluster including every run folder, so the laptop's
  older copies replaced the log and metrics files of jobs that were running; they kept
  writing to the replaced files. Only the run being launched is copied now.
- An agent that is only waiting for its runs gives its session slot to a substep queued
  for one, and starts again when a run ends. Two agents waiting hours on cluster jobs
  used to keep every other substep from starting.
- An agent can no longer report its substep "blocked" while its own runs are still going
  (waiting for runs or cluster slots is not a block); it ends its turn and hlab wakes it
  when each run ends.
- A remote run whose folder on the machine was deleted is settled with Slurm's exit
  code, or recorded as lost, instead of counting as running and being re-synced forever.
- A remote run whose launch failed no longer counts as running forever (it used to keep
  its substep's agent waiting); it is recorded as not started, with the reason in its log.
- A substep whose agent waits for its run now reads "Run in progress" instead of
  "Waiting for you", and no longer offers a Continue that did nothing.
- Why an independent check could not run (usage limit, timeout, unreadable answer) is
  written to the decision log, so it is still there after a restart.
- Agents' own `ssh`, `scp`, `rsync` and `git` commands share one connection per host too,
  through small wrappers hlab puts first on their PATH.
- hlab opens one SSH connection per host and reuses it for every read, sync and poll,
  instead of logging in for each command (clusters rate-limit repeated logins).

## 0.3.0

### New
- **Desktop app rebuilt on Tauri and Svelte**, replacing the GPUI studio: board and
  workflow graph, playbook, project chat and substep feeds, Timeline, Runs (with metric
  charts), Review, Git, Compute, Decision log, Settings and a status bar with Work, Lead,
  Checker and ETA menus.
- **Workflow revisions.** Ask the lead to change a running workflow (for example, redo
  finished code as notebooks); review which substeps are kept, redone, replaced, removed
  or out of date, and approve it as one change recorded in the decision log.
- **Paste images** from the clipboard into the chat or a new plan's prompt.
- **VPN per connection.** Each compute target can name the VPN it needs (GlobalProtect
  and others); hlab checks it before using that target and can connect it on demand.
- **Packages for Debian (.deb), Fedora (.rpm) and Arch Linux**, each install-tested in CI,
  next to the Linux tarball, macOS and Windows builds.
- Usage limits are remembered per backend until they reset, and AGY's used-up quota is
  recognised as a limit.

### Fixed
- Cancelling a run stops its whole process group, locally and over SSH.
- A Slurm job's end is read from `sacct` once `squeue` has forgotten it.
- Finished substeps are committed off the workspace thread; files over 20 MB and files
  with non-ASCII names are handled safely, and commits never pick up unrelated staged work.
- A restarted substep shows as working rather than blocked, and a stopped substep stays
  stopped across restarts.
- A second launch shows the running window instead of starting another hlab.
