# Decision log

This file records product direction and implementation constraints so future agents can
continue the work without reintroducing rejected concepts. Update it when a decision
changes; distinguish confirmed requirements from assumptions.

## Confirmed product decisions

- **Prompt-first planning:** a researcher gives one prompt; Assay drafts a workflow in
  planning mode. No implementation starts until the researcher reviews and explicitly
  approves the proposal. Revisions happen through the planner conversation; after approval,
  changes go through a workflow revision that the researcher reviews and approves the same
  way (2026-11-29).
- **Workflow hierarchy, not cards:** the user-facing unit is a workflow made of major
  steps, each containing actionable substeps. Do not make manual card creation the
  primary studio flow or describe the interface in card terms.
- **Dependencies are flexible:** major steps are groupings, not an implied sequence.
  Substeps may depend on one or more other substeps, or have no prerequisites. Independent
  substeps may run concurrently; dependencies must be respected before work starts.
- **Prompt and chat input:** planning and agent conversations accept ordinary text and
  URLs, and support local file and image attachments.
- **Earlier studio requests:** button hover feedback should be visible; Claude usage reset
  times should use local time; font size should be adjustable with VS Code-style keyboard
  shortcuts (`Ctrl+=`, `Ctrl+-`, `Ctrl+0`, or `Cmd` on macOS).
- **UX is a top priority (2026-11-27).** Judge changes by the researcher's journeys: first
  launch, open or create a project, prompt, review and approve the plan, watch the work,
  answer questions, hit the usage limit, review results. Each needs crisp type, visible
  hover and focus states, clear hierarchy, plain wording, and visible running, waiting and
  failed states.
- **GPUI studio (2026-11-27).** The studio is being rewritten in GPUI with `gpui-kit` 0.11.
  The egui studio (`crates/rlab-gui`) stays only until the GPUI studio reaches parity,
  then it is deleted.
- **Themes (2026-11-27):** built-in Graphite (neutral dark), Nord, Light and High contrast.
  Every theme is editable: accent, base colours, font size, UI scale, density and corner
  radius. The researcher's display resolution is left as it is; Assay must look sharp at
  the current 1704×1065.
- **Claude through the subscription (2026-11-26).** Sessions use the unmodified `claude`
  CLI in stream-json mode, signed in by the researcher. An Anthropic API key is optional,
  stored only in personal config, and the model and effort can be switched. When the usage
  limit is reached, the studio offers to continue on one of the two other backends or to
  snooze until reset. (Updated 2026-11-27: the "use an API key" choice was removed from
  the limit dialog; API billing is only a Settings choice.)
- **Independent checker (2026-11-26):** Codex by default, configurable: backend, model,
  rubric, gates and pass policy. No work counts as done until it passes the checker.
- **Research safeguards (2026-11-26):** the agent asks the researcher at decision points.
  Python follows the owner's rules (uv, ruff, pyright, pytest). Runs can go to local, SSH
  or Slurm targets. Each project gets a rules skill built from the owner's rule packs,
  which the researcher can edit.
- **Data, models and decks (2026-11-27):** a dataset viewer, Hugging Face and Kaggle
  search and pull with recorded revision and licence, and presentations or slide decks
  generated to a brief.
- **Every step is configurable (2026-11-27):** playbook steps are editable per project.
- **Project configuration lives in the repository (2026-11-27)** so it syncs (`research/`
  settings, playbooks, rubrics and targets, the rules skill, `AGENTS.md`). API keys, recent
  projects and other personal settings stay in `~/.config/rlab`.
- **Commits never credit Claude or any AI (2026-11-26).** Sessions disable attribution, the
  studio strips AI co-author lines, and new projects get a `commit-msg` hook that removes
  them.
- **Code structure (2026-11-27):** sources are organised by domain. Traits are used where
  several types share behaviour. Files stay under about 400 lines and functions under
  about 40, following Rust best practices.
- **Shared enums and helpers (2026-11-27):** every enum shared across modules or crates
  has its own file in `rlab-core/src/types/` and is reused, never re-typed as strings
  (card kind, status, gates, step kind, model, effort, permission mode, billing, checker
  backend, check policy, severity, run kind/state, target kind, hub/asset). Common
  helpers live in `rlab-core/src/util/` (`fs`, `lock`, `hash`, `text`). Enums that carry
  one protocol's data (errors, refusals, agent events, trace events) and view-local tab
  enums stay next to their code.

- **Agent activity is always visible (2026-11-27):** a running agent shows a spinner,
  what it is doing in plain words and for how long, in the agent panel, the top bar and
  on its workflow card. Agent replies are rendered as Markdown, never raw.
- **Plan review with step notes (2026-11-27):** Approve and Discard stay pinned above the
  proposed workflow. The researcher can select one or more steps (major steps or
  substeps) and send a shared sticky note; the planner receives the exact step ids and
  revises the proposal with `propose_flow`.
- **Pickers never block the window (2026-11-27):** file and folder dialogs use the
  desktop portal through GPUI and answer asynchronously.

- **Workflow graph (2026-11-27):** the approved workflow and the plan under review are
  drawn as a dependency graph (columns by depth, a colour per major step, live status per
  substep); clicking a node opens the substep, or selects it for a note during review.
- **Skip-all-prompts mode (2026-11-27):** a fourth permission mode runs agents with
  `bypassPermissions`, chosen for the neuroscience project. Questions to the researcher
  still arrive (an ask rule keeps `ask_user` routed in every mode); the remote-run and
  budget approvals are dropped in this mode only.
- **Brand and releases (2026-11-27):** the Assay logo lives in `assets/brand/`. Linux,
  macOS (Apple silicon `.dmg`, unsigned) and Windows (installer and zip) packages are
  built by `.github/workflows/release.yml` on version tags and published as GitHub
  Releases; ordinary pushes run nothing, to save Actions minutes.

- **Project chat and the lead (2026-11-27):** the right panel is one project-level chat
  with a lead agent that reads all the work and acts on it (message, start or stop a
  substep's agent, commit and push), logging every action. Planning stays a separate
  conversation. Substep conversations are shown read-only under the graph, with a note
  to the step. The lead never takes a session slot.
- **Every project keeps a decision log (2026-11-27):** `research/decision-log.md` is
  created with the project and records plans, approvals, steps, gates, checks, the
  researcher's answers, the lead's actions and agents' own decisions with reasons.
- **Questions pop up; interrupted work can be resumed (2026-11-27):** agents' questions
  open a dialog over the studio and a desktop notification; work cut off by closing
  Assay is offered for resuming on the next start.
- **The independent check is optional (2026-11-27):** a check can be skipped per
  substep (e.g. when the checker runs out of usage) or turned off per project; a
  skipped check is recorded as skipped, never as passed.
- **Codex beyond checking (2026-11-27):** when a backend's usage limit is reached, the
  limit banner offers to continue paused sessions on either of the two other backends
  (Codex or AGY when Claude hits its limit, and so on); and
  Codex is selectable as the agent backend per project (`[agents] runs_on`) or per
  substep (`[agents.substeps]`), driven via `codex app-server` with dynamic tools for
  `ask_user` and lead controls, and shown in the footer. Designs went to Figma first.
- **Design in Figma first (2026-11-27):** new UI is drawn in the "Assay — Studio design"
  Figma file (dark and light) and reviewed before it is built.
- **Status bar and folding panels (2026-11-27):** a footer shows the backends and models
  doing the work, running the lead and checking it; clicking Work, Lead or Checker opens
  a quick-edit popover above the footer to change backend, model, effort, permissions or
  independent checks in place. Side panels and sections fold away.
- **Backend switches and the usage-limit fallback (2026-11-27):** "Continue with" saves a
  fallback (`.rlab/state/backends.json`, not committed) that lasts until the limited
  backend's reported reset time, or until the researcher ends it ("Back to Claude" in the
  footer); with no reported reset time it lasts until ended. While it lasts, every agent
  configured for the limited backend starts on the fallback, including queued cards,
  newly ready substeps and agents started after a restart, and agents that hit the limit
  meanwhile move too. When it ends, running agents move back between turns and stopped
  ones on their next start. A switch never cuts off a turn: a stopped or snoozed agent
  only changes its config (nothing starts outside `max_sessions`), an agent between turns
  restarts on the new backend, and a working agent switches when its turn ends. Each
  agent remembers the backend it last ran on, so every move comes with a handoff, and
  every move, fallback and backend setting is logged here with the real previous backend
  and why. The Work popover separates "this substep" from the project default, and the
  lead has its own models (`[agents.lead]`).
- **AGY backend (2026-11-27):** Antigravity CLI (`agy acp`) is supported as a third agent
  and checker backend alongside Claude Code and Codex, with `[agents] agy_model`, session
  resume under `agy/<agent>` in `sessions.json`, and `RLAB_HOST=agy` on `rlab mcp`.
- **Offline self-improving harness boundaries (2026-11-27):** mutable orchestration
  policies live in `rlab-core/src/agent/harness_policy.rs` (remediation prompts,
  distilled handoffs, code-gate diagnostic excerpts, refusal-loop hints), separated from
  protected gates, checkers, budgets and guardrails (`harness_guard.rs`). `rlab harness
  mine` mines raw traces and verdicts for failure clusters, and `rlab harness check-diff`
  enforces the mutable allowlist and RRSI prompt parsimony ceiling offline before PRs.

## Working agreements

- While another agent (Copilot or Codex) is editing the tree, Claude reviews read-only and
  changes code only after the researcher says the hand-off is done (2026-11-27).
- Every agent keeps this log current: add decisions with dates, and mark anything the
  researcher has not confirmed as a proposal.

## Current implementation choices

- A proposal is stored as major steps containing substeps. Each substep has a stable id
  and a **required** `depends_on` list; an empty list means it can start independently.
  Unknown fields are rejected. Validation rejects duplicate/unknown ids, uppercase ids,
  self-dependencies, cycles (the error names the cycle), outputs outside the project or
  on Assay's own records, gates other than G2/G3, and unknown subagents
  (`rlab-core/src/project/plan/`, 2026-11-27).
- Each saved draft has a revision (a hash of its contents). Approval names the revision
  the researcher reviewed and is refused if the planner has revised it since. Approval runs
  under a project lock (`research/.rlab/lock`) as one transaction; if undoing a failed
  approval also fails, the error lists the leftover files (2026-11-27).
- Prerequisites are enforced in core: `complete_step` refuses a task whose prerequisite
  substeps have not passed (`Refusal::WaitingOn`), whoever calls it. Planners cannot
  complete steps or report themselves blocked (2026-11-27).
- Only one plan is drafted at a time; it can be discarded. A running workflow can be
  abandoned, which marks its unfinished substeps abandoned (nothing is deleted) so a new
  workflow can be planned (2026-11-27).
- Playbooks generated for planners and substeps live in `research/generated/`, apart from
  the researcher's own overrides in `research/playbooks/` (2026-11-27).
- Approved substeps use the existing task execution, session, trace, and checker
  infrastructure internally. The studio presents the grouped workflow, not those
  implementation-level task records.
- Ready substeps start up to the configured `[agents] max_sessions` limit. A dependent
  substep waits until every prerequisite has passed its independent check.
- There is no workflow-level root task or final aggregate checker. Each substep owns its
  execution and independent check; add a workflow-level review only after defining who
  owns its recovery when it fails.
- The workflow manifest is stored in `research/workflow.json`. Per-substep execution and
  review history remains in the existing task files and `research/traces/`.
- The Settings modal groups Agent, Core checker, Skills, Claude MCP, Project, Compute targets and
  Appearance. The interactive core agent can run on Claude Code, Codex or AGY (project
  default in `[agents] runs_on`, with per-substep overrides in `[agents.substeps]`);
  Claude's model accepts supported aliases such as `fable` or a full model ID, Codex uses
  the account default unless `[agents] codex_model` is set, and AGY its own default
  unless `[agents] agy_model` is set. The lead can have its own models in
  `[agents.lead]`. Effort applies to Claude and Codex; AGY has none. The checker can use
  Codex CLI, Claude Code, AGY CLI, or a configured custom command, with an optional model
  ID; when the model comes from `~/.codex/config.toml` the studio warns that Assay cannot
  verify the sign-in accepts it.
  Additional MCP server definitions are personal (`~/.config/rlab/agent.json`) and are
  merged with Assay's reserved, per-session `rlab` server.
- Custom MCP server commands run on the researcher's machine when a Claude session starts;
  inspect server definitions before saving them.
- Attachments are selected locally and sent as local path references in planning prompts
  or chat messages; links remain ordinary message text. The agent must be able to read the
  selected path. The studio does not upload or copy attachment contents.
- Project display names are stored in `[project].name` in `research/rlab.toml`; renaming
  changes the displayed name only and does not move the project folder.
- The top-bar `X` minimizes the studio to the system tray when tray initialization
  succeeds. The tray restores the window and provides an explicit Quit action.
- **Workflow ETA (2026-11-28).** The footer always opens with the approved workflow's ETA
  (time left and finish time); clicking it lists each unfinished substep's time left and
  where it came from. A substep's remaining time is its agent's latest `update_eta`
  estimate counting down; otherwise the planner's `estimate_minutes` scaled by how long
  finished substeps took against theirs; otherwise the median finished substep. Time is
  active work: trace gaps over 30 minutes count as idle unless a run is in progress, and
  timing starts at the agent's first activity, because approval writes "step entered"
  into every trace at once. A schedule simulation runs the rest in dependency order within
  `max_sessions`. Substeps with no estimate at all are left out and the ETA says "≥".
  It assumes the researcher answers waiting questions at once. Recomputed on the tick
  every 30 seconds or when files change, never while drawing.
- **Done substeps can be reopened, and are checked again (2026-11-28).** A substep that
  passed its check shows "Done" instead of "Stopped" and no Start button; a substep being
  checked hides Start and the note, since its agent has nothing to do on that step.
  "Reopen with notes…" moves it back to the step before the checker, resets the review
  gate to pending and clears the bound hash, records the notes in its trace and the
  decision log, and starts its agent in its own conversation with the notes. A reopened
  substep never keeps its old pass. Substeps already built on the old result are named to
  the agent and the researcher but not redone automatically.
- **Claude session ids are saved only once Claude confirms them (2026-11-28).** Assay used
  to save a new Claude session id before starting Claude; a start that ended before
  Claude wrote anything left an id for a conversation that never existed, and resuming it
  failed with "No conversation found". The id is now saved from Claude's start message,
  as Codex thread and AGY session ids already were. A saved id Claude does not know is
  forgotten and the agent starts again in a new conversation, with a notice; nothing is
  lost, because no conversation existed. The exit is reported only after the agent's
  stderr has been read (up to 2 s), so its error message is never missing.
- **Substeps keep moving without the researcher (2026-11-28).** The run monitor used to
  report a run only if it had seen it running, so a run that started and ended between
  two looks (4 s; a smoke run) was never reported and its agent waited forever. After the
  first look, any run that finishes is now reported once. An agent that ends its turn
  with its substep unfinished, nothing to answer and no run going is told to carry on, at
  most twice in a row (reset by the researcher's message or a completed step); after
  that it shows "Stopped before finishing its step". While it waits on its own run, its
  status says "Waiting for run rN to finish" instead of waiting for the researcher.
- **Automatic commits hold all of a substep's work (2026-11-28).** Besides the files an
  agent writes with its tools, a substep's commit holds its declared outputs and the
  files it names in `complete_step`'s `files` (lock files, generated figures, downloads);
  gitignored paths are skipped. Assay's own records get their own commit, and every
  minute done substeps that were never committed are committed. Failed automatic commits
  go to the decision log as well as the screen.
- **Files written by shell commands belong to the agent that ran them (2026-11-28).**
  When an agent's shell command ends, the files git reports as changed and modified since
  it started (not ignored, not under `.rlab/`) are recorded as that substep's produced
  files, so they are committed with it and shown to the checker. Commands of two agents
  running at once both get a shared file; it is committed with whichever finishes first.
- **Remote runs keep their job id; plan-status substeps count as at work (2026-11-28).**
  Checking a remote run copied its whole remote folder back, including the `run.json`
  uploaded before submission, which overwrote the local record's Slurm job id; Assay then
  lost the job and its agent waited forever. Fetches now leave `run.json` and `job.sbatch`
  alone. Workflow substeps keep the `plan` status while their agent works, so the
  carry-on nudge and the "Waiting for run" status now apply to `plan` as well as
  `implement` (planners excepted).
- **A Compute tab for every place work can run (2026-11-28; designed in Figma first,
  approved).** It lists the targets in `~/.config/rlab/targets.toml` (any number of Slurm
  clusters and SSH servers, added, edited and removed there; a `label` names an account,
  e.g. "Hatem"), this computer, Kaggle and Hugging Face. A Slurm account shows, from one
  read-only ssh call: free GPU slices by type, CPUs and memory per node on its partition,
  the queue and why jobs wait, its QoS limits against what it uses, fair-share, its jobs
  (Assay's linked to their substep, others marked outside Assay; cancel asked twice),
  recent jobs, the disk behind home and its Assay folder, and a file browser with log
  previews. Accounts on the same machine are read together and shown side by side. Kaggle
  comes from its CLI (its weekly GPU hours are only on its website, so the tab links
  there); Hugging Face from its API with the saved token passed to curl on stdin. Per-user
  disk quotas are not read yet. Every read runs in the background.
- **The Git tab works like VS Code's Source Control (2026-11-28; designed in Figma
  first, approved).** A connected project shows its repository (with a link to its GitHub
  page), the branch, a Sync button (pull, then push) and a ⋯ menu (pull, push, fetch,
  change or remove the remote, copy its URL, open on GitHub), with a warning when commits
  are not on the remote. A project that is not on GitHub yet offers Publish (private or
  public, through `gh repo create`) or Connect an existing repository (the researcher's
  repositories from `gh repo list`, or any URL). Changes list the researcher's work
  apart from Assay's records, with stage, unstage and discard (asked twice); Commit
  commits what is staged, or everything when nothing is. "Write the message with the
  lead" hands the commit to the project chat. The GitHub account shows who is signed in
  through `gh`, with sign-in in the browser (Assay shows the one-time code), switch and
  sign out; Assay never sees the token.
- **The top bar's status opens a list (2026-11-28).** Clicking the working, check and
  queue counts lists each agent with what it is doing; a row jumps to its substep.
- **Questions answer on double-click (2026-11-28).** One click on an option highlights
  it; a double-click answers with it at once. The Answer button is unchanged.
- **A connection carries its own VPN (2026-11-28).** A compute target may name the VPN
  it needs under `[targets.<name>.vpn]` (GlobalProtect portal, NetworkManager connection
  or a tunnel interface). It is part of the connection, not of the computer, so different
  connections can sit behind different VPNs; GlobalProtect only counts when its gateway
  is on the portal's site. Assay checks the VPN before reading a cluster or starting a
  run, and the Compute tab shows its state with Connect VPN and Copy command. Assay never
  stores VPN credentials. Connections can be saved for all projects or for this project
  only (`research/targets.toml`).
- **Every Slurm option has its own field (2026-11-28).** A setting with a line break is
  refused when targets.toml is read: it would smuggle extra `#SBATCH` lines or ssh
  arguments. `qos` is a field (it was previously written into `partition`, which made
  the cluster reader find no nodes).

- **A stopped substep stays stopped (2026-11-29).** Stopping a substep, by the
  researcher or the lead, puts it on hold (`.rlab/state/held.json`). Assay no longer starts
  it by itself, neither as a ready substep nor for its own follow-ups (check findings), and
  it is no longer offered for resuming after a restart. Only an explicit start releases
  it: Start, Continue, a message, the lead starting or messaging it, or resuming it. Before,
  nothing recorded the stop, and the record of what was working froze while an earlier
  resume offer was unanswered, so stopped substeps were offered again after a restart
  (seen with r0012 to r0014 on 2026-11-28).

- **Usage limits are remembered per backend (2026-11-29).** A backend that hits its
  limit is recorded in `.rlab/state/backends.json` with its reset time (an hour when the
  backend does not say), so the limit outlives the session that hit it and a restart.
  AGY's "Individual quota reached … Resets in 3h50" counts as a limit. The limit banner
  lists backends that are free first and marks one that is out of quota too with its
  reset time, so the suggestion never points at a backend that cannot work (on
  2026-11-28 agents were moved onto AGY while it was out of quota).

- **Automatic commits run off the workspace thread and share one git slot
  (2026-11-29).** A passed check only queues its substep; a background pass commits
  (running the project's hooks) and pushes, then reports back on a later tick, so a slow
  hook or push no longer freezes every screen. The app has one git slot
  (`rlab-app/src/git_slot.rs`): the Git tab's actions are refused while it is taken and
  automatic commits wait for it. Read-only git calls set `GIT_OPTIONAL_LOCKS=0`, and the
  Git tab reads git at most every two seconds unless a git action just finished.
- **Commit all in the Git tab (2026-11-29).** With nothing staged it commits the work and
  Assay's records but leaves out files over 20 MB, as substep commits do, and says which.
  When only Assay's records changed, there is nothing for the researcher to commit. Status
  is read with `-z`, limited to the project folder, so accented names, renames and
  projects inside a larger repository work.

- **Automatic commits leave nothing of Assay's behind (2026-11-29).** On a real project
  a substep's "Finish substep" commit left files its runs wrote untracked
  (`runs/r3/env.json`, `exit_code`, …: the run process writes them, no agent tool
  reports them), substeps a revision took out were never committed, and the workflow's
  own records stayed modified. Now: a substep's commit holds every file in its own
  `research/experiments/<task>/` folder. Model weights (`.pt`, `.pth`, `.ckpt`,
  `.safetensors`) stay out of automatic commits whatever their size, reported in the
  decision log with the files over 20 MB. Catch-up commits each abandoned substep whose
  card or trace changed on its own ("Drop substep: …"), with only its records and its
  experiment folder: files it produced elsewhere may be what its replacement is working
  on. Assay's records now also hold the workflow's and the lead's traces, the decision
  log, cards and traces git tracks that were removed (a planner's
  after approval), and the card and trace of each substep still waiting to start. A
  substep counts as started once its trace shows any activity (its card stays `plan`
  while its agent works), and then nothing of it is committed until it is done.
  Approving a revision starts a commit pass at once: the records as "Approve workflow
  revision N", with the rule files that revision wrote (named in its change record in
  `.rlab/workflow-history/`; only in this commit, since an agent at work may later edit
  a nested `AGENTS.md`), then the substeps it dropped. Records are committed once per pass,
  before the substeps. The Git tab's Commit all still leaves out only files over 20 MB.
- **An approved workflow changes through revisions (2026-11-29; approved design).** On
  2026-11-28 the researcher of a real project decided to rewrite every finished code
  substep as notebooks; the lead's `propose_flow` and the studio both refused because a
  workflow was active, the "plan" lived only in the lead's chat, and cluster runs were
  restarted with code about to be rewritten. Now the researcher asks in the project chat
  (the lead calls `propose_revision`) or with Change the workflow (board, Ctrl+K). A
  revision planner reads every substep's status, check and outputs and submits with
  `submit_revision`: the whole workflow after the change, one verdict per current
  substep (keep, redo with a change note, replace with named new substeps, remove), new
  substeps, and additions to `AGENTS.md`/`CLAUDE.md`. Assay rejects a kept substep whose
  work changed and works out the downstream impact itself: a started substep built on a
  redone or new one is out of date (`stale`) and reruns once that passes. While a
  change is drafted and reviewed, workflow substeps with no running agent are held
  (`.rlab/state/revision-held.json` records which, so only those are released);
  running agents and runs keep going and the review lists the ones the change makes
  obsolete, with Stop and Cancel. The review shows the diff, the time left before and
  after (the ETA code, with changed substeps starting over) and the slice-hours earlier
  runs of the rerun work used. Approving runs under the project lock, off the workspace
  thread, as one transaction: the manifest gets `revision: N+1`, the old one goes to
  `.rlab/workflow-history/<id>-r<N>.json` with the change next to it (committed with
  Assay's records), redone substeps go back to work with their note and are checked
  again, replaced and removed ones are abandoned and kept as `retired`, new ones get
  tasks, holds are released, and every change goes to the decision log. Every run
  records the revision it started under (old records read as revision 1); run cards
  show it and say when a later revision superseded the results, and claims and the run
  gate only count runs since a substep last changed.
- **Agent skills per role (2026-11-29, design approved by the researcher).** Settings has
  a Skills tab: every installed Claude Code plugin with skills (from
  `~/.claude/plugins/installed_plugins.json`, whatever version is installed), the
  researcher's `~/.claude/skills` and the project's `.claude/skills`, each skill with a
  switch for Lead, Planner, Substeps and Checker. The choice is `[skills]` in
  `.rlab/rlab.toml` (`lead`/`planner`/`substeps`/`checker` lists of `pack/skill` ids, and
  `[skills.packs]` with the version of each pack used). Without `[skills]` the defaults
  apply: substeps get superpowers test-driven-development, systematic-debugging,
  verification-before-completion and receiving-code-review; the planner brainstorming and
  writing-plans; the lead systematic-debugging and verification-before-completion; the
  checker nothing. using-git-worktrees, finishing-a-development-branch,
  subagent-driven-development, dispatching-parallel-agents, executing-plans,
  using-superpowers and requesting-code-review are off with a "why off" note (they fight
  Assay's own commits, workflow and checker); writing-skills and diagnosing-superpowers are
  off without one. Skills that are not installed are listed as such and not given.
  When superpowers is missing the tab offers `claude plugin install
  superpowers@claude-plugins-official` (user scope).
  - *Assumption, not confirmed:* the researcher's personal skills and the project's own
    skills (Assay's `project-rules`) default to on for every role but the checker, because
    Claude agents saw them before this change.
  - Each session gets its role's skills from one folder, `.rlab/state/skills/<role>/`
    (copies of the chosen skill folders in `.agents/skills/`, a `.claude-plugin/plugin.json`
    named `rlab`, rebuilt only when a source changes). Claude Code: `--plugin-dir` plus
    session-only `--settings` that switch every installed plugin with skills off
    (`enabledPlugins`) and hide personal and project skills (`skillOverrides: off`), so the
    agent sees exactly the chosen ones (as `rlab:<skill>`). Codex: `skills/extraRoots/set`
    on its own app-server before the thread starts. AGY: `additionalDirectories` on
    `session/new`, `session/resume` and `session/load` (AGY skips linked skill folders,
    hence copies). The Claude checker gets the same plugin and the Skill tool next to its
    read-only tools; the AGY checker gets `--add-dir`.
  - Limits: AGY always loads the skills in `~/.gemini/config/skills` (user-wide, cannot be
    hidden per session; the tab says so); `codex exec` has no per-run skill folder, so a
    Codex checker runs without skills; Codex keeps its own built-in skills. Assay never
    edits `~/.claude`, `~/.codex` or `~/.gemini` for this.
- **Automatic updates (2026-11-29; approved design).** The desktop app checks
  `latest.json` (Tauri's updater format) at startup and every 6 hours, shows "Update to
  X.Y.Z" in the top bar with the release notes, downloads in the background, and installs
  only when no agent is working (`agents.summary()` working count 0) or when the
  researcher quits; a click on Install waits for the agents too (an install replaces the
  `rlab` CLI they call, and on Windows closes Assay), and the count is read again after
  the download. Restarting into the new version is refused while agents work.
  Settings → Updates has "Check for updates" and "Install updates automatically" (both on,
  in `~/.config/rlab/agent.json` under `updates`) and Check now. How it installs depends
  on how Assay was installed, detected at start (`commands/updates/kind.rs`): Tauri's
  updater (`tauri-plugin-updater` 2.14, which still builds on Tauri 2.12) replaces the
  macOS app and the AppImage and runs the Windows NSIS setup program (which replaced Inno
  Setup so it can run silently; the portable zip and old Inno installs only get a link);
  an install in `~/.local` gets the signed tarball, unpacked and installed by its own
  `install.sh` as the researcher; `.deb`/`.rpm`/Arch packages are downloaded and installed
  with pkexec only when the researcher clicks Install, falling back to the `sudo` command
  and the file's path. Every download is checked with minisign against the public key in
  `tauri.conf.json`, and its signature must name the version the manifest offers, so an
  old signed release cannot be passed off as new. The release workflow builds the macOS
  app/.dmg, the NSIS installer and the AppImage with Tauri's bundler, signs the tarball and
  Linux packages with `tauri signer sign --app-version`, and publishes `latest.json`, the
  `.sig` files, and notes from the tag's `CHANGELOG.md` section (no section, no release).
  The tag must match the app's version. The macOS bundle id is now Tauri's
  `io.github.hatemsaadallah.rlab` (it was `dev.rlab.studio`), so 0.3.0 users install the
  next version by hand once on macOS and Windows.
- **Update address (2026-11-29; open).** The manifest address is one constant,
  `crates/rlab-desktop/src/commands/updates/endpoint.rs`:
  `https://github.com/HatemSaadallah/rlab/releases/latest/download/latest.json`. The
  repository is private, so the check fails ("Releases of a private repository cannot be
  checked") until the researcher makes releases public or moves them; then only that
  constant changes.

## Provisional assumptions

- **One active workflow per project.** A *new* workflow is blocked until the current
  workflow's substeps are done or it is abandoned. Changing the active workflow,
  including finished steps, is done with a revision (above), never by planning a second
  workflow. Earlier revisions are kept in `.rlab/workflow-history/`; finished or
  abandoned workflows are not yet kept as a history of their own.
- **Generate all substeps up front.** This was chosen as a pragmatic default, not confirmed
  as a permanent product requirement.
- Existing task/card files and CLI commands remain supported internally for compatibility;
  their presence should not drive the new studio's user-facing workflow.

## Proposals awaiting the researcher's decision

These come from Claude's review of 2026-11-27 and are **not** confirmed:

1. **Define what a substep executes.** Today a substep reuses a task that runs a whole
   playbook, which makes four levels (workflow → major step → substep → playbook steps).
   Proposal: a substep is one task with one playbook, and the studio shows it that way.
2. **Keep workflow history.** Proposal: archive each workflow as
   `research/workflows/<id>.json`, with a pointer to the current one, and keep every
   planner revision, so an approved plan is never lost when a new workflow starts.
   (Revisions of one workflow are now kept, 2026-11-29; whole workflows are not.)
3. **Failure and re-planning.** Define what happens to dependent substeps when a substep
   fails its check or is blocked, and allow re-planning only the affected part, with
   re-approval. (Re-planning with re-approval exists as revisions since 2026-11-29; what
   happens automatically after a failed check is still open.)
4. **Attachments and reproducibility.** Paths outside the project are invisible to the
   checker, remote targets and collaborators. Proposal: an option to copy attachments
   into `research/attachments/`, on by default for files used while planning.
5. **Synthesis substeps.** Rather than a workflow-level checker, the planner may add a
   normal "synthesis" substep that combines results and is checked like any other.

## Open follow-ups

- **Progress on the review (2026-11-27):** phase 2 core safety is done (items 1–4, 7, 23,
  25 and part of 28), plus item 5 (the planner is stopped only after approval succeeds).
  The egui app (`rlab-gui`) and `egui_term` are excluded from the workspace build until
  their Git, Data, Deck and Playbook views are ported to the studio; then they are deleted.
  Next: a live end-to-end test in the studio on a real project, then phases 3–5.

- **Review of 2026-11-27:** a review (not kept in the repository) ranked 29 findings and gives a
  fix order. The most urgent: prerequisites enforced only in the studio, a missing
  `depends_on` silently allowed, approval racing a new proposal, `tick()` running inside
  `render()`, a full reload on every agent event, no hover states, and incomplete themes.
  Fix them after the hand-off, in the order the review gives.

- Decide whether a history of whole workflows or multiple simultaneous workflows are
  needed (revisions of the active workflow are kept since 2026-11-29) before
  changing the single-manifest behaviour.
- If attachment UX needs drag-and-drop or clipboard image paste, add it separately from
  the initial file-picker and path-reference support.
