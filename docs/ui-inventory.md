# rlab-studio UI inventory (GPUI → Tauri 2 + Svelte 5 port)

Base path for every `file:line`: `crates/rlab-studio/src/` (removed since; see git history). `ws` = `Studio.workspace` (`rlab_app::workspace::Workspace`).

## 0. Startup, Workspace wiring, global state

**main() (main.rs:708)**
- `extend_path()` (main.rs:687) adds `~/.local/bin`, `~/.cargo/bin`, `/opt/homebrew/bin` and `/usr/local/bin` to PATH if they exist. It uses an unsafe `set_var` before any thread starts, so `claude`, `codex` and `uv` are found when Assay is launched from a desktop menu.
- Project root (main.rs:710-714): `argv[1]`, else `rlab_app::projects::recent().first()`, else `"."`.
- Window: `app_id = "rlab"` (APP_ID, main.rs:51) matches `rlab.desktop`. `build.rs` embeds `assets/brand/rlab.ico` on Windows. `windows_subsystem = "windows"` (main.rs:3).
- Tray (main.rs:729-745): calls `tray::host_available()` then `tray::create(sender)` over `async_channel::bounded(16)`.
  - On success: `studio.tray_icon = Some(icon)`.
  - On failure: `eprintln!("rlab runs without a tray icon: …")`.
- Window close (main.rs:748-756): with a tray, the window minimizes and is not closed; without one, Assay quits.
- Tray action loop (main.rs:757-771): `Show` calls `window.activate_window()`; `Quit` calls `cx.quit()`.

**Studio::new (main.rs:83)**
- Font key bindings (main.rs:84-98).
- Waker (main.rs:99-105): `async_channel::bounded(1)`, then `Workspace::open(&root, Arc::new(move || wake.try_send(())))`. The bounded(1) channel coalesces wakes.
- Wake task (main.rs:108-120): every wake runs `ws.tick()`, `refresh_status_bar()` and `cx.notify()`.
- 1-second timer task (main.rs:121-139): runs `ws.tick()` and `refresh_status_bar()`. It redraws only if tick returned true or `ws.agents.summary().0 > 0`, which keeps elapsed times live.
- Composer `InputState`, placeholder "Message, paste a link, or attach files". Enter without Shift calls `submit_composer` (main.rs:140-148).
- Initial `refresh_status_bar()` (main.rs:174).

**What rlab-app does with this**
- `Workspace::open` (rlab-app/src/workspace/mod.rs:81) reloads the project and loads `Interrupted` and `BackendState`.
- `Workspace::tick` (rlab-app/src/workspace/tasks.rs:18) does, in order:
  - starts or drains the `Monitor`;
  - `run_finished`, then pumps agents and drains the queue;
  - collects finished checks and runs autocommit;
  - reloads, nudges idle agents, frees slots;
  - runs checks and starts ready workflow tasks;
  - tracks interrupted work, refreshes the ETA and catches up missed commits.

**Studio struct (main.rs:53-80)**

Fields: `workspace`, `composer`, `attachments: Vec<PathBuf>`, `appearance`, `create`, `settings`, `inspector`, `review`, `graph_view`, `git`, `log_view`, `question`, `resume`, `step_note`, `panels`, `compute`, `activity_menu_open`, `status_bar`, `menu_bar`, `focus`, `tray_icon`, `chat_scroll`, `chat_seen: (Option<card>, len)`.

Sub-state structs:
- `Panels` (collapse.rs:15)
- `Inspector { tab, runs }` (inspect.rs:34)
- `PlanReview { selected: BTreeSet<StepRef>, note }` (plan_review.rs:18)
- `GraphView { scroll, pan, drag_node, suppress_click, positions, loaded_root }` (graph.rs:34)
- `GitPanel` (git_view/mod.rs:33)
- `DecisionLogView { entries, filter, read_at, error }` (decision_log_view.rs:17)
- `QuestionPopup { answer, selected, later, announced }` (question_popup.rs:17)
- `ResumeBanner { expanded }`
- `StepNote { input, open, reopen }` (substep_feed.rs:30)
- `ComputePanel` (compute_view/mod.rs:51)
- `StatusBar` (status_bar/mod.rs:40)
- `SettingsPanel` (settings/mod.rs:43)
- `Appearance { prefs, colors[4], error }`
- `CreateForm { mode, location, plan_prompt, plan_attachments }` (create.rs:24)

None of this UI state is persisted, except appearance and graph tile positions.

**Render (main.rs:575)**
- Calls `appearance.layout()` (sets the rem size) and `graph_view.sync_root(&ws.root)`, which reads positions from disk when the project changes.
- Vertical stack: top bar, resume banner, new-project row, body, footer, settings dialog.
- Overlays, in this order:
  - error bar: `ws.error` with "Dismiss" → `ws.error = None` (main.rs:653-669);
  - footer popover;
  - activity menu;
  - question popup (topmost).
- Body routing (main.rs:584-632):
  - no project: "No research project here. Open one, or create a new project from the top bar.";
  - `prompt_tab_open() || empty_project()`: the plan-from-prompt page;
  - otherwise three columns: [board or left rail] [inspector] [agent panel or right rail].

## 1. Main layout and collapse (collapse.rs)
- `Panels { list, chat, graph, feed, summary_open, groups: HashSet<major id> }`.
- `rail()` (collapse.rs:35): a 40px strip with a «/» button (tooltip "Show the workflow"/"Show the chat"), an optional live marker and the label written vertically. The chat rail shows `card_marker(ws.agents.state(chat_target))` (main.rs:609-619).
- `collapse_button()` (collapse.rs:118): «/», tooltip "Hide the …".
- `section_header()` (collapse.rs:86): ▸/▾ toggle with hover background. Used for Graph, Activity (feed) and each major-step group.

## 2. Top bar (main.rs:496-571)
- "rlab" label, the in-window menu bar (`menus::install`), and the project name from `projects::display_name(&ws.root)`.
  - If that fails, it falls back to `projects::folder_name` and adds "Project name: {err}" to the status text.
- "Plan from prompt" primary button (create.rs:57), shown when `ws.has_project() && !empty_project()`; sets mode to Prompt.
- Activity button (§9).
- Status text, joined with "  ·  ":
  - "Usage limit reached" when `ws.agents.limit_reached()`;
  - "GPU {util}% · {used}/{total} GiB" from `ws.monitor.gpu`.
- "Settings" button → `settings.open(&ws.root)`.
- "×" button.
  - Tooltip with a tray: "Keep running in the tray (quit from the tray menu)".
  - Tooltip without one: a GNOME AppIndicator hint.
  - Click: minimize with a tray, quit without one.

## 3. Board / Workflow list (main.rs:178-372)
- 270px wide, header "Workflow" plus a collapse button. With no project, only the header shows.
- With `ws.workflow`:
  - `proposal.title`, and `proposal.summary` cut to 120 chars (SUMMARY_PREVIEW) with a "More"/"Less" toggle;
  - statuses from `rlab_app::graph::substep_statuses(workflow, project, &ws.agents)` (main.rs:237);
  - each major step is a foldable header with a colour square `graph::major_color(i)`, folding tracked in `panels.groups`;
  - each substep: `workflow.task_of(step.id)`, skipped if the card is missing. The row shows the title, `activity::card_marker(ws.agents.state(id))`, `status.label()` (or "Unknown") and a backend badge when it differs from the project default (status_bar/badge.rs:66). The selected row (`ws.selection.card`) gets the accent background. Click → `ws.select_card(&id)` and clears the composer.
- Without a workflow: "Start with one prompt to create a workflow."
- Extra cards below:
  - planner cards (`rlab_core::project::plan::is_planner`), labelled "Planning";
  - cards with no parent that are not the workflow card, labelled "Prior task".
  - Click → `ws.select_card`.

## 4. Inspector tab shell (inspect.rs:131)
- Tabs: Playbook (default), Timeline, Runs, Review, Git, Compute, Decision log. The selected tab is primary.
- Clicking Git calls `refresh_git()` synchronously; clicking Decision log calls `log_view.invalidate()`.
- Git, Compute and Decision log work without a card. The other tabs show "Select a research card." when nothing is selected.

## 5. Playbook (main.rs:374-492)
- No `ws.view`: "Open a research project and select a card to view its playbook."
- Planner card selected: plan review (§11).
- Card is a workflow task:
  - title (xl), then a foldable "Graph" section with `workflow_graph`. Node look = status plus selected (the current substep, from `workflow.substep_of_task`). Node click → `ws.select_card(workflow.tasks[substep])`.
  - substep header, `step.summary`, then the substep feed (§7).
- Then `view.nodes` (FlowNode): each row shows the title and `format!("{:?}", node.state)`, i.e. the Debug text.
  - Click toggles `ws.selection.step`; closing also clears `selection.event`.
  - Expanded: one line per `view.trace[i].label()`, or "No recorded events".

## 6. Graph (graph.rs)
- `rlab_app::graph::layout(proposal)` (graph.rs:236). Nodes are 200×78 with 52/16 gaps; the viewport scrolls above 460px.
- Tile positions:
  - `load_positions(root)` when the root changes (graph.rs:58);
  - `save_positions` when a drag ends (graph.rs:126);
  - `clear_positions` via a ghost "Reset layout" button, shown only when custom positions exist (graph.rs:294-305).
- Mouse:
  - drag the background to pan (4px threshold, offset clamped);
  - drag a tile to move it freely (clamped ≥ 20px); the node mouse-down stops propagation;
  - a click is ignored right after a drag (`suppress_click`);
  - cursor is an open hand, closed hand while dragging; hovering a node gives a primary border.
- Node: major-step colour stripe, 2-line title, status row (spinner when Working, plus `status.label()`).
  - Border: primary while dragging, warning when selected, else the status colour.
  - Status colours (graph.rs:213-224): Done = success; Working = primary; NeedsYou/Paused = warning; Checking = info; Blocked = danger; Ready/Queued = foreground; Waiting/Abandoned = muted.
- Edges: cubic bezier plus arrowhead. Accent colour when the target is Working, Ready or NeedsYou; otherwise muted.
- Legend of major steps, and the hint "Drag tiles to arrange".

## 7. Substep header, feed, composer, status cards, reopen (substep_feed.rs + substep_feed/)

**Header (substep_feed.rs:62)**
- Title, then "Runs on" with one button per `AgentBackend::ALL` (Claude, Codex, AGY).
- Current backend = the running session's backend, else `backend_to_start(task)`, which combines cached settings with `ws.agents.backend_to_start`.
- Click → `ws.set_substep_backend(&task, backend)` + `reload_status_bar()`.
- Shows `live.deferred.describe()` while a switch is pending.

**Feed: foldable "Activity" section (panels.feed)**
- Status card (below) plus buttons:
  - "Continue" when Idle → `AgentCommand::Continue`;
  - one toggle: "Cancel" when Queued (→ Stop), "Stop" when running (→ Stop), otherwise "Start" (→ Start). Hidden when settled (not running and status Done or Check);
  - "Reopen with notes…" (substep_feed/reopen.rs:19) when status is Done and not running; toggles `step_note.open`/`reopen`.
- Check controls (substep_feed.rs:269), only when the card status is Check:
  - if `ws.checks.last_error` is set and no check is running: "The checker could not run: {err}" and "Retry check" → `ws.start_check`;
  - always: "Skip the check" → `ws.skip_check(task, reason)`. Reason is "skipped by the researcher" or "the checker could not run ({error})".
- Reopen box (reopen.rs:41): input, "Reopen" button and a hint. Submitting → `ws.reopen_substep(task, note)`.
- Chat: the last 40 items (FEED_ITEMS) of `live.chat`, drawn with `chat::chat_item`. No session: "No activity yet."
- Waiting first prompt: if `ws.agents.first_prompts[task]` is `FirstPrompt::Researcher` and the agent is not running, shows "Sends when its agent starts: {first line}".
- Feed composer: placeholder "Ask this agent something, or tell it what to do". Enter or "Send" → `send_step_note` (substep_feed.rs:330).
  - Status Done: appends SETTLED_NOTE (substep_feed.rs:19).
  - Status Check: appends CHECKING_NOTE (substep_feed.rs:24).
  - Then sends `Send` if running, else `StartWith`. Reopen mode calls `ws.reopen_substep` instead.

**Status card (substep_feed/status.rs)**
- No card: the generic `activity::status_card(state, "Its agent")`.
- Not running: `settled_card`:
  - Done, gate G4 Skipped: "Done" / "Marked done without its independent check…";
  - Done: "Passed its independent check…";
  - Check with `ws.checks.is_running`: "Being checked" with a spinner;
  - Check: "Waiting for its check";
  - Blocked, NeedsYou, Abandoned: their own cards;
  - NotStarted and `ws.worked_on.contains(task)`: "Paused".
- Idle and `rlab_app::workspace::at_work(card)`:
  - runs from `ws.monitor.running_runs(task)`: "Waiting for run {runs} to finish";
  - `live.nudges >= MAX_NUDGES`: "Stopped before finishing its step".
- Otherwise the generic status card.

## 8. Activity visuals (activity.rs)
- Tone per `AgentState` (activity.rs:13). Hint text per state (activity.rs:29-45), e.g. "{who} is working. You can add context or interrupt below." and "It starts when a session slot frees up."
- `status_card`:
  - marker: spinner when Working or Queued, else a dot;
  - headline: shimmering `activity` when Working, else `state.headline()`;
  - `elapsed_label(since.elapsed())`;
  - indeterminate `Progress` bar while working;
  - the hint.
- `top_bar_status`, from `agents.summary()`: "N agent(s) working" (spinner) and "N need you" (warning dot).
- `card_marker`: spinner for Working/Queued; dot for NeedsYou, LimitReached and Idle; nothing otherwise.

## 9. Activity button and menu (activity_menu.rs)
- Button = the pills plus "N check(s) running" (`ws.checks.running_count()`) and "N queued" (`ws.agents.queue.len()`). Click toggles `activity_menu_open`.
- Rows (activity_menu.rs:31), most urgent first:
  - each `ws.agents.live` key (sorted): NeedsYou "Waiting for your answer"; LimitReached "Stopped by its usage limit"; Working "{activity} · {elapsed}". NeedsYou rows sort first;
  - then `ws.checks.running_cards()`: "The independent checker is reviewing it";
  - then `ws.agents.queue`: "Waiting for a free session slot".
- Row title from `agent_title` (resume_banner.rs:116): LEAD_ID shows "The lead", otherwise the card title.
- Empty: "Nothing is running."
- Placement: absolute, top 52px, right 120px.
- A mouse-down on the backdrop closes the menu. A mouse-down on a row → `jump_to_agent`: the lead sets `panels.chat = false` (opens the chat); others call `ws.select_card`.

## 10. Create forms (create.rs)
- Modes: Closed, Project, Prompt.

**New project row (File > New Project, Ctrl+N)**
- "New project", path input (placeholder "Project folder path"), "Browse" (folder picker "Choose folder"), "Create project", "Cancel".
- Create (create.rs:282):
  - empty path: error "Enter the folder path for the new project.";
  - `projects::is_project(folder)`: error "That folder already contains a research project.";
  - otherwise `ws.handle(Request::Create(folder))`. On success (root matches and has a project) the form resets, switches to Prompt and clears the composer.

**Plan from prompt page (create.rs:125)**
- Shown in Prompt mode or for an empty project. Header "Plan from prompt" with "Describe the goal once…". "Cancel" only appears when the project is not empty.
- Textarea (18 rows).
- "Attach files" (multi-file picker, de-duplicated) and the note "Files and images are passed to the planner as local paths." Chips read "Image: name" or "File: name", each with "Remove". `is_image` (agent.rs:375) decides by extension.
- "No work starts until you approve the proposed workflow."
- "Generate plan" (create.rs:268):
  - blank text and no attachments: error "Enter a prompt for the plan.";
  - otherwise `prompt_with_attachments(text, files)` → `ws.create_plan(&prompt)`. Returns true on success, then the form resets.

## 11. Plan review (plan_review.rs)
- No `ws.plan_draft`: "Planning" / "The planner is reading your request and the project…"
- Review bar:
  - title, and "{n} major steps · {m} substeps · click steps to leave a note";
  - "Discard plan" → `ws.discard_plan(id)`;
  - "Approve workflow & start" → `ws.approve_plan(id, &draft.revision)`;
  - neither asks for confirmation; both clear the selection.
- Body:
  - summary;
  - graph with status None; clicking a node toggles `StepRef::Substep`;
  - major-step blocks (title and summary), selectable as `StepRef::Major`;
  - substeps: title, summary, "Starts right away, alongside other ready substeps" or "After X, Y", "Produces …", "Gate {g}: {title}", and a ✓ checkbox.
- Sticky note, floating over the list while something is selected (the list gets 300px of bottom padding):
  - heading "Note on 1 step" or "Shared note on N steps";
  - chips from `rlab_app::review::label(proposal, step)` with "×" to remove;
  - textarea, placeholder "Your suggestion for the selected steps";
  - "Clear selection";
  - "Send to planner" (plan_review.rs:355): empty note → error "Write a note before sending it."; otherwise `rlab_app::review::note_message(proposal, &selected, &note)`, sent as `Send` if the planner is running, else `StartWith`. Then clears.

## 12. Lead chat / agent panel (agent.rs, chat.rs, limit.rs)
- `chat_target()` (agent.rs:16): the selected planner card, otherwise `LEAD_ID`. Substep agents never show in this panel; they show in the feed.
- Header: "Workflow planner" or "Project chat", plus collapse. The lead adds the subtitle "The lead answers questions about all the work and acts on it for you."
- Status card for "The planner" or "The lead".
- "Start agents for child tasks" → `AgentCommand::StartSweep` (agent.rs:74-83), when the target card's kind is Sweep. In practice this is unreachable, because the target is always a planner or the lead.

**Live session controls**
- `limit::usage_meters(live.usage)`.
- `session_choices` (limit.rs:76):
  - Model buttons, Claude only (`Model::CHOICES`: Default, Fable, Opus, Sonnet, Haiku) → `SwitchModel`;
  - Effort buttons (`Effort::ALL`), not for AGY → `SwitchEffort`;
  - the selected choice is primary and not clickable.
- Limit banner (limit.rs:133) when `live.limit_hit` or `snooze_until`:
  - snoozed: "Snoozed. The session resumes by itself in {countdown}." and "Cancel snooze" → `CancelSnooze`;
  - otherwise "Your {backend} usage limit is reached. It resets at {local} (in {Hh MMm})." plus the box "Continue with X or Y" (handoff text from limit.rs:252), with buttons "Use X" (primary) and "Use Y" → `ContinueWith(target)` + `reload_status_bar()`, and "Snooze until reset" → `Snooze` (disabled when `resets_at == 0`).

**History**
- Scroll area, followed by `follow_chat()` (agent.rs:160). It auto-scrolls to the bottom when already at the bottom or when length or target changes. A target change also clears attachments.
- Item types (chat.rs):
  - User: right-aligned bubble, markdown;
  - Agent: selectable markdown `TextView`;
  - Question: card with "Question" and "You answered: …";
  - Notice: muted, or danger when it is an error;
  - Tool: one line with …/✓/✗ and `describe_tool(name, summary)`, plus "subagent" when nested. The `ask_user` tool line is hidden.

**Pending request (`live.pending.front()`) replaces the composer**
- `ask_user` (ASK_TOOL):
  - the question; one button per option (→ `Resolve { allow: true, answer: label }`) with its description;
  - composer input, attachments, "Attach files";
  - "Answer" → `Resolve` with the composer text; "Skip" → `Resolve { allow: false }`.
- Other permission requests: "Allow {display_name}?", the raw JSON input (scrolls at 180px), "Allow" and "Deny".
- Queued: no composer at all.

**Composer**
- Input, attachment chips, "Attach files".
- Main button: "Send", or "Start planning" for a planner that isn't running.
- "Interrupt" when running and `busy_since` is set; "Stop" when running.
- Submit matrix (agent.rs:206-230):
  - answering a question: `Resolve` with the text;
  - running with text: `Send`;
  - stopped with text: `StartWith`;
  - stopped with empty text: `Start`;
  - running with empty text: nothing.
- Text is built with `prompt_with_attachments`.
- Enter (`submit_composer`, agent.rs:194): a pending `ask_user` is answered; any other pending request is ignored; otherwise submit.

**limit.rs helpers**
- `countdown()` formats "Hh MMm" from `unix_now`.
- Meters: `ProgressCircle` 76px for 5-hour and 7-day. Danger at ≥95%, warning at ≥75%.
- "Usage limits have not been reported yet."; "resets at {local_clock} (in …)".

## 13. Question popup (question_popup.rs)
- `waiting_questions()` (question_popup.rs:47): every live session whose front pending request is ASK_TOOL, sorted by card id.
- Each new `request_id` triggers a desktop notification (§27). This runs inside render.
- Shows the first question not in `later`, as a modal with a 55% black backdrop.
- Content:
  - "Question" pill and "from {title}" (adds "· {n} waiting" when more than one);
  - question text, and the optional `header`;
  - options: "(Recommended)" is stripped from the label and shown as a pill; description below.
- Interaction:
  - click selects an option; double-click (`click_count >= 2`) answers with it immediately;
  - free-answer input "Or write your own answer…", and the hint "The agent waits until you answer. Later keeps it waiting in its chat.";
  - "Later" adds the request to `later` (in memory only);
  - "Answer": typed text wins over the selected option. Neither → error "Pick an option or write an answer first." Otherwise `ws.command(card, Resolve { allow: true, answer })`.
- No keyboard handling: no Enter, no Escape.

## 14. Timeline tab (inspect.rs:196)
- `ws.view.trace`, newest first. Empty: "No events recorded for this card."
- Row: `event.step` and `event.label()`. Click → `ws.select_event(i)`.
- Selected row shows details by kind:
  - Gate: its reasons;
  - Verdict: its summary;
  - FileProduced: "SHA-256 …";
  - Question: the answer, or "Awaiting answer";
  - Message/ToolCall: "Session …\nMessage {uuid}".

## 15. Runs tab (inspect.rs:54-129)
- `refresh_runs()` is called from render. The cache is keyed by (root, card) and kept for 4 seconds or while loading.
- Background `run_rows()`:
  - `rlab_core::runs::record::list(root, card)`, newest first;
  - state from `run.local_state(root)`: "Running", "Succeeded" or "Failed (exit N)";
  - row "{run} · {kind:?} · {target} · {state}";
  - if `metrics.jsonl` exists: `metrics::read` and `metrics::summary`, one line per metric "{name} {last} · min · max · N samples".
- Results apply only if the request timestamp still matches.
- "Reading run records…" while loading; "No runs recorded for this card." when empty.
- Rows are plain text.

## 16. Review tab (inspect.rs:241)
- Gates: "{gate} · {state}" from `card.meta.gates`.
- "Review in progress…" while `ws.checks.is_running`. Otherwise, if the status is Check: "Run checker" → `ws.start_check(&id)`.
- Shows `ws.checks.last_error`.
- Verdict from `rlab_core::checker::latest_record(&ws.root, id)`, read from disk on every render:
  - "Verdict #{n} · {summary}";
  - per checker result, then findings "{severity:?} · file:line\nmessage" with `suggested_fix`;
  - none: "No checker verdict recorded."

## 17. Git tab (git_view/)
**State and refresh**
- Snapshot read synchronously on the UI thread (mod.rs:95): `git::status`, `git::remote_url`, `git::log(root, 8)`, `settings::load_git`.
- `refresh_git()` (mod.rs:106) runs `git::is_repo` and drops the selected diff if that file is gone. It runs when the tab opens, on first render, and after every action.
- No timer.

**Not a repository**
- "This project is not in a git repository yet." and "Start tracking it with git" → `git::init_if_needed` → "Started a git repository."
- Loading: "Reading the repository…". A message line (success or danger) sits above the cards.

**Network actions: `git_background` (mod.rs:192)**
- Only one runs at a time: the `busy` flag disables every git button. Shows "Working…".
- Runs on the background executor; the result goes through `git_result` and a refresh.

**Repository card (repository.rs), when a remote exists**
- Green dot and slug from `github::web_repo(remote)` (or the raw URL). "Open on GitHub ↗" → `open_url`. Branch chip "⎇ branch".
- Sync button: "↑ a ↓ b Sync", or "Publish branch" when there is no upstream → background `git::sync`, "Synced with the remote."
- "⋯" menu:
  - Pull (`git::pull`, "Pulled."), Push (`git::push`), Fetch (`git::fetch`);
  - "Change remote…": URL input, "Save" (`git::set_remote`, "Remote saved.") and "Cancel";
  - "Remove remote" (`github::remove_remote`, no confirmation);
  - "Copy remote URL" (clipboard, "Copied the remote URL.");
  - "Open on GitHub".
- Sync note texts (repository.rs:175): branch not on the remote, ahead, behind, or both.

**Publish card (publish.rs), when there is no remote**
- "This project is only on this computer", branch chip, explanation.
- "⇪ Publish to GitHub" toggles the publish form and prefills the repo name with `projects::folder_name(root)`.
  - Form: "{login} /", name input, Private/Public toggle, "Publish" (disabled unless signed in) → background `git::create_github_repo(root, name, public)` → "Published to {url}".
- "Connect an existing repository…" toggles the connect form. The first open loads `github::repositories(30)` in the background.
  - States: "Listing your repositories…" or an error.
  - Rows show "owner/name" and private/public. Click → `git::set_remote(root, url + ".git")` → "Connected to {url}. Sync to push your commits."
  - URL input (placeholder "…or paste a URL: git@github.com:you/project.git") plus "Connect".

**Commit card (changes.rs:27)**
- Input placeholder says "Message (Ctrl+Enter to commit)", but no Ctrl+Enter handler exists.
- Commit button: "✓ Commit {n} staged" or "✓ Commit all ({n})", disabled when there are no changes.
  - Empty message: "Write a commit message first."
  - Commits with `git::commit` if anything is staged, else `git::commit_everything`.
  - Then writes `rlab_core::project::decisions::by_researcher(root, None, "Committed {hash}: {msg}")` (changes.rs:293).
  - Message: "Committed {hash}.", or a note that the decision log write failed.
- "Commit & Sync": disabled with no changes or no remote. Commits, then background `git::sync`, "Committed and synced."
- "Write the message with the lead": sends LEAD_COMMIT_REQUEST (changes.rs:17) to `LEAD_ID` as `Send`/`StartWith`, opens the chat, and shows "Asked the lead to write the commit; follow it in the project chat."

**Changes card**
- `is_record()` (changes.rs:22) puts `.rlab/*` and `research/decision-log.md` into the records group.
- "Your work" with a count, or "Nothing to commit."
- Folded "Assay records" group with the hint "cards, traces and checks; Assay commits them as substeps finish".
- Row: file name, folder, "staged" tag, and a U/A/D/R/M letter from `change.describe()`.
- Click toggles the selection and runs `git::diff(root, change)` synchronously; shown monospace, max 360px.
- Actions on the selected row:
  - "+ Stage"/"Unstage" (`git::stage`/`git::unstage`);
  - "↺ Discard" asks first ("Delete this new file?" or "Throw away these changes?") with "Yes, discard" (`git::discard`) and "Keep".

**Automation card (history.rs:13)**
- "Auto-commit: on/off" and "Auto-push: on/off" → `settings::save_git(root, &next)` → "Git settings saved." Plus explanatory text.

**Account card (account.rs)**
- Background `github::account()` runs on first render, and again after sign-out.
- States:
  - "Checking GitHub…";
  - error;
  - gh not installed: "The GitHub CLI (gh) is not installed";
  - signed out: "Not signed in to GitHub" plus "Sign in with browser";
  - signed in: initial avatar, login, "Switch account", "Sign out" (background `github::sign_out(login)`).
- Sign-in (account.rs:154):
  1. background `github::start_sign_in()`;
  2. a code row: "Enter this code on the GitHub page that just opened:", the code, "Copy code", "Waiting for GitHub…";
  3. `cx.open_url(github::DEVICE_URL)`;
  4. background `github::finish(sign_in)` → "Signed in to GitHub as {login}." or "GitHub sign-in did not complete."

**Recent commits**: hash, subject, when (last 8).

## 18. Compute tab (compute_view/)
**Loading model**
- `Load<T>` is Loading, Ready(T, Instant) or Failed(String).
- First render: `reload_targets()` runs synchronously: `targets::load_for(root)` plus `targets::read_file(project_targets_path)` to work out which targets live in the project file. Then `refresh_vpns()` runs a background `vpn.state()` per target that has a VPN.
- Default selection: the first non-`LOCAL` target, else This computer.
- `ensure_loaded()` (mod.rs:145) runs on every render. It starts any missing read, including other Slurm accounts on the same machine (`same_cluster`: host after "@").
- `refresh_compute()` (mod.rs:200):
  - Target: `recheck_vpn`, then background `rlab_core::runs::vpn::require(&name, &target)?` and `compute::slurm::snapshot(&target, &name)`;
  - Local: `compute::local::snapshot(root)`;
  - Kaggle: `compute::hubs::kaggle_account`;
  - Hugging Face: `compute::hubs::hugging_face`.
- Background helper `in_background` (mod.rs:246). There is no timer; data stays until "Refresh".

**List (list.rs)**
- "Compute" header. A load error shows "targets.toml: {err}".
- Each target: title "label · name"; line "{kind} · {machine} · {partition} · {client} VPN".
- Target status, in order: VPN problem ("VPN not connected" / "VPN on {gateway}"), "Not read yet", "Reading…", "Could not connect", or "{free} GPUs free · N of your jobs running".
- "This computer": "{disk} disk free" (warning below 10 GB).
- Kaggle and Hugging Face: "Connected", "Could not read" or "Not read yet".
- "+ Add compute" and the hint "A Slurm cluster or an SSH server, reached with your SSH key."

**Target detail (slurm.rs)**
- Missing: "This target is no longer in targets.toml."
- Header: title, kind pill, "host · checked X ago", "Edit", "Remove" (asks "Remove this target?" → "Remove"/"Keep"), "Refresh".
- VPN strip.
- SSH targets show only Files. Slurm shows "Reading the cluster over SSH…" or the error, then:
  - Capacity tiles (capacity.rs:9): GPUs free with per-type bars, CPUs free, memory free to allocate, queue counts with the top 3 pending reasons.
  - Limits card: QoS pill; fair-share (below 0.25 shows a warning text); meters for GPUs, CPUs and running jobs, "{used} of {max|no limit} in use"; wall time. If none: "The cluster did not report limits for this account."
  - "Also on this cluster:" chips, "{label}: g of max GPUs, n jobs" or "open to read"; click selects that account.
  - Nodes: state dot (drain/down in red), CPU bar, "{alloc}/{total} CPUs · {mem} free", "free a100×2" or "no GPU free".
  - Jobs (jobs.rs):
    - "Your jobs" with a "Recent ▸/▾" toggle; empty: "No jobs running or waiting.";
    - row: state pill, name, id;
    - "→ {card title}" when the job name starts with a card id (click → `ws.select_card`), else "outside rlab";
    - detail for running or waiting jobs;
    - "Cancel" → confirm "Cancel job"/"Keep" → background `rlab_core::compute::files::cancel_job(host, id)` → "Cancelled the job." This drops the snapshot, so `ensure_loaded` reads again;
    - Recent list: state (COMPLETED green, else red), name, "id · elapsed".
  - Storage: mount bar "{used} of {size} used", "Your Assay folder: X" or "The Assay work folder is not there yet.", and a note that per-user quotas aren't read.

**Files (remote_files.rs)**
- Breadcrumbs start at `workdir` (or "~"). "Copy SSH command" copies `ssh {host}`.
- "Show files" → background `files::list(host, path)`. States: "Listing…", error, "Empty folder."
- Rows: ▸ for folders, · for files, human size, modified time.
- Folder click opens it; file click → background `files::tail(host, path, 40)`, preview "{file} · last 40 lines" in monospace. Breadcrumb click goes up.

**VPN (vpn.rs)**
- Strip states: "VPN connected · {via}"; "{client} is connected to {gateway}, not this connection's VPN"; "Needs its {client} VPN, which is not connected"; error; "Checking the VPN…".
- "Connect VPN" (only if `vpn.connect_command()` exists and the VPN is down) → background `vpn.connect()` then `vpn.state()`.
  - Shows "Connecting {name}'s VPN…", then "VPN connected. Press Refresh to read the cluster." or the error. Drops the Slurm snapshot.
- "Copy command" copies the connect command line. "Check again" → `recheck_vpn`.

**Add/Edit form (form.rs)**
- Title "Add compute" or "Edit compute". Kind: Slurm cluster or SSH server.
- 11 fields (form.rs:17-44): name, label, host, workdir, env_setup, plus Slurm-only partition, qos, gres, time, mem, cpus.
- VPN client: No VPN, GlobalProtect (Portal field), NetworkManager (connection field), Interface (tunnel interface field, shown for all clients).
- Scope: "Save for: All my projects | This project only". Note: "Assay connects with your SSH key through the system ssh; it never stores passwords or keys."
- "Test connection": empty host → "Enter the SSH login first."; otherwise "Connecting to {host}…" and background `rlab_core::compute::ssh(&host, "hostname")` → "Connected: {name}".
- "Save":
  - cpus must parse as a whole number ("CPUs must be a whole number.");
  - path from scope: `targets::targets_path()` or `project_targets_path(root)`; neither available → "Neither XDG_CONFIG_HOME nor HOME is set.";
  - `target_edit::save(path, name, &target)`; if renamed or moved between files, also `target_edit::remove(old_path, old)`;
  - success: "Saved {name} for {scope}.", reload targets, recheck VPN, select it.
  - The name is not validated in the UI.
- "Cancel".
- Remove → `target_edit::remove` → "Removed {name}. Runs that used it keep their records."

**This computer (hubs.rs:43)**
- GPUs: name, utilization bar ("% busy"), memory bar ("GiB"), "°C · W". None: "No NVIDIA GPU found (nvidia-smi gave nothing)."
- Memory and "Disk (this project's drive)" meters, "{free} free of {total}".

**Kaggle**
- Error: "{err}. Is the kaggle CLI installed and signed in?"
- "Signed in as {name} (kaggle CLI)" or a no-username message.
- "Weekly GPU and TPU hours" with "Open Kaggle settings ↗" (https://www.kaggle.com/settings).
- Notebooks (n), "ran {when}"; Datasets (n), "{size} · updated {when}".

**Hugging Face**
- No token: "No Hugging Face token on this computer. Sign in with `hf auth login`…"
- "Signed in as {user} · {orgs}"; counts of models, datasets and spaces; "Open on Hugging Face ↗".

**Formatting helpers**: `size_kb`, `ago` ("just now", "N min ago", "N h ago"), `human` bytes.

## 19. Decision log tab (decision_log_view.rs)
- `rlab_app::decision_log::read(root)` runs in render when the data is older than 3 seconds or was invalidated (synchronous).
- Header: "Decision log" and "research/decision-log.md · committed with the project · newest first".
- "Open file" → `cx.open_with_system(rlab_core::project::decisions::path(root))` if the file exists.
- Filters (`LogFilter::ALL`): Everything, Decisions, Your choices, Checks.
- Errors in danger colour. Empty: "Nothing recorded yet. Plans, approvals, checks and decisions appear here as the work happens."
- Entries grouped by `entry.day`. Row: time; author badge (researcher → "you", "lead", "agent", anything else → "rlab"); task title from the card; `what`; "Because {why}".

## 20. Status bar and ETA chip (status_bar/)
**Cache (status_bar/mod.rs:87)**
- Holds: `settings::load(root)`, `ProjectChecks::load(root)`, `settings_error`, `CheckerSummary::read()` (calls `effective_model`, which reads `~/.codex/config.toml`) and `effective_agy_model()`.
- Refreshed every 5 seconds (REFRESH) from both the tick and the wake task, on the UI thread. `reload_status_bar()` forces a read.

**Chips, left to right**
- ETA (eta.rs), only with a workflow, from `ws.eta`:
  - error: "unavailable";
  - `None`: "all substeps done";
  - else `span_label(minutes_left)`, prefixed "≥ " when `unknown > 0`, with detail "done ~{local_when(finish_unix)}". Warning colour when `waiting_on_you > 0` or any substep is overdue.
- Fallback: `ws.agents.active_fallback()` → `fallback.describe()` and "Back to {from}" → `ws.end_fallback()`.
- "Settings unreadable: {err}".
- Work:
  - with nothing selected: `work_summary()`, e.g. "3 on Claude · 1 on Codex";
  - otherwise "{backend} · {model}";
  - detail (status_bar/mod.rs:207): effort, permissions, and "ChatGPT sign-in" / "Antigravity" / "API key" / "subscription".
- Lead: "{backend} · {model}" for `LEAD_ID`.
- Checker: `summary.label` with "⚠" when there is a warning. Labels (status_bar/checker.rs:25): "Off (skipped)", "{name} (not configured)", "unreadable checker settings", "{backend} · {model} · reasoning {effort} · ChatGPT sign-in|Antigravity".
- Usage: "5-hour X% · 7-day Y%" from the first live session that reports usage.
- Backend colours: Claude = primary, Codex = info, AGY = success.

**badge.rs**
- `agent_badge`: a running session's backend and model, else the configured ones.
- `live_model`: "{requested} (switching…)" or the running model.
- `configured_model`: Claude "{model} (configured)", Codex "account default", AGY the configured model, else the AGY default, else "default".

**Clicking a chip**: `toggle_footer_menu()` (footer_popover/mod.rs:55) reloads settings and puts the current model in the custom-model field.

## 21. Footer popovers (footer_popover/)
**Shared**
- Backdrop mouse-down closes. The card stops propagation and has a title and "Close". Placement: bottom 34px, left 200/450/610/12px.
- `model_picker`: preset buttons, the custom field ("Custom model ID (blank = default)") and "Apply".
- Presets: Claude uses `Model::CHOICES`. Codex and AGY use hardcoded lists (footer_popover/mod.rs:22-29): `CODEX_MODELS` has 2 entries, `AGY_MODELS` has 5 (Gemini 4 Neon/Carbon, 3.8 Flash, Claude Opus 5.5).
- Every save re-reads with `settings::load`. If that fails it refuses: "Cannot change the settings: {err}" (mod.rs:253).

**Work popover (work.rs)**
- Selected card that isn't the lead: "This substep runs on" → `ws.set_substep_backend`, plus the pending-switch note.
- "Project default (substeps without their own choice)" → `ws.set_project_backend`.
- "Work model (shared by all substeps)" → `settings::save_agents` (`model` / `codex_model` / `agy_model`). If the selected substep runs on that backend, also sends `SwitchModel` or `SwitchBackendModel`.
- "Effort (Claude and Codex)" (AGY shows "AGY has no effort setting.") → save, plus `SwitchEffort` to the selected substep.
- "Permissions (from each agent's next start)" (`PermissionMode::ALL`: Accept edits, Ask before edits, Plan only, Skip all prompts) → save.
- Footnote: "A working agent finishes its turn before a change applies."

**Lead popover (lead.rs)**
- "Lead backend" → `ws.set_substep_backend(LEAD_ID, b)`.
- "Lead model (only the lead; substeps keep theirs)": "Same as work" plus the non-blank presets → `settings::save_lead_models(root, &agents.lead)`. If the lead is live on that backend, sends `SwitchModel(claude_model_for(LEAD))` or `SwitchBackendModel(codex/agy_model_for(LEAD))`.

**Checker popover (footer_popover/checker.rs)**
- "Independent checks" On/Off → `settings::save_checks_enabled`.
- "Backend" (`CHECKER_BACKENDS`) → `save_primary_checker(root, name, backend, model)`. The model carries over only within the same backend.
- "Checker model" picker (not for the custom-command backend) → `save_primary_checker`.
- Warning text. Errors: "Cannot change the checker: …"

**ETA popover (footer_popover/eta.rs)**
- Error: "The ETA could not be worked out: …". `None`: "Every substep of the workflow is done."
- "About {span} left, done around {when}".
- Assumption lines (eta.rs:54): `max_sessions` (0, or up to N at once); waiting on you; unknown estimates; `plan_scale` when it differs from 1.
- Rows sorted with agent estimates first. 12 shown, then "and N more".
- Row: title; time or "no estimate yet"; source ("its agent's estimate", "agent: {note}", "plan ×s", "plan", "like a typical finished substep", "being checked"), prefixed "past its estimate ·" when overdue.

## 22. Settings dialog (settings/)
**Opening and loading**
- Opened from the top-bar button, File > Settings, View > Appearance… (which does not switch to the Appearance tab) and Ctrl/Cmd+,.
- `SettingsPanel::load` (settings/mod.rs:115) runs synchronously on the UI thread:
  - `project_root` if `is_project`;
  - `accounts.refresh_all()`, which runs 3 CLIs (§23);
  - `settings::load(root)` (failure sets `shared_error`) and `settings::load_prefs()`;
  - input sync; `settings::project_name`;
  - `ProjectChecks::load` and `checks.selected()`;
  - text files: `layout::config_path`, `targets::project_targets_path`, `targets::targets_path`, and the MCP servers as pretty JSON.
- Dialog 960×680. Header "Settings" with "Close"; footer message (red for errors, primary for info) with "Done". Unsaved edits are dropped on the next open.
- Tabs: Agent, Core checker, Claude MCP, Project, Compute targets, Appearance.

**Agent tab (settings/agents.rs)**
- Intro: project defaults in `.rlab/rlab.toml`, personal settings in `~/.config/rlab`.
- "Runs on" backend buttons (local state until saved), explanation, "Codex model (optional)" and "AGY model (optional)" inputs.
- "Core model · Claude Code": alias buttons that fill the model input, plus the free input.
- "Accounts & sign-in" with "Refresh all" ("Refreshed account status for all backends.") and the account rows.
- "Current Claude usage limits": meters, or "Usage circles appear after Claude reports limits for a session."
- Effort buttons; Permissions buttons.
- "Concurrent agent sessions: N" with − and + (1 to 8, MAX_SESSIONS_LIMIT).
- Billing: "Claude subscription" or "Anthropic API key", plus "Personal API-key helper command" input and note.
- "Save agent settings" (agents.rs:250-307):
  - refuses if `shared_error` ("Not saved, so the file is not overwritten with defaults…");
  - empty model → "Enter a model alias or model ID.";
  - API billing without a command → error;
  - `settings::save_agents(root, &shared)`, then `settings::save_prefs(&personal)` (`use_api_key`, `api_key_command`). If only the second fails: "Project settings saved, but personal settings failed";
  - reloads the project TOML text; "Saved. New agent sessions will use these settings."; `status_bar.invalidate()`.

**Account rows (settings/account_rows.rs)**
- One per backend: Claude Code, Codex, AGY. Dot is success, warning or danger.
- Headline: email, "Signed in", "Not signed in" or "Unavailable: …"; detail line below.
- "Log in" (primary) or "Log out", not offered for AGY; "Refresh".
- Log in → `accounts::start_claude_login` / `start_codex_login` → "…sign-in started. Complete the browser flow, then click Refresh."
- Log out sets the status to signed out.
- Refresh → `read_*_account` → "Refreshed {backend} account status." All of this is synchronous.

**Core checker tab (settings/checker.rs)**
- No project: "Open a research project to choose its core checker."
- Toggle "Independent checks: on / off / settings unreadable" (disabled when unreadable). Saves immediately with `settings::save_checks_enabled` → "Saved the check setting."
- Explanation of what Off means; "Editing the first selected checker: {name}".
- Backend: Codex CLI, Claude Code, AGY CLI, Custom command. Model input.
- "Save core checker" → `save_primary_checker(root, name, backend, model)` → "Saved {program} as the core checker." It does not invalidate the status bar, so the footer lags up to 5 seconds.
- "Project config: {path}".

**Claude MCP tab (settings/mcp.rs)**
- Explanations and a JSON textarea.
- "Save MCP servers":
  - parse as `BTreeMap<String, Value>` ("Invalid MCP JSON: …");
  - `validate_servers` (mcp.rs:19): name not empty and not "rlab"; value is an object with a string `command` or `url`;
  - `settings::save_prefs`, reverting on error → "Saved personal Claude MCP settings."
- Preview "Assay's generated session configuration", built in the UI: `rlab_app::agents::live::rlab_binary()`, args `["mcp"]`, env `RLAB_PROJECT` and `RLAB_CARD` (selected card, or "selected-substep").

**Project tab (settings/project.rs)**
- No project: "Open a research project to edit project settings."
- Config path. "Project display name (folder unchanged)" input plus "Save project name": reads the file, `settings::with_project_name(source, name)`, `save_toml` → "Saved project display name."
- Full `rlab.toml` textarea plus "Save project config": `save_toml`, then reloads the agent, checker and name fields.

**Compute targets tab (settings/targets.rs)**
- Project path, textarea, "Save project targets"; personal path, textarea, "Save personal targets".
- Without HOME/XDG: "Personal targets require HOME or XDG_CONFIG_HOME."
- Saves with `save_toml`. The Compute tab's cache is not reset, so it stays stale.

**`save_toml` (settings/mod.rs:245)**
- `settings::validate_toml` ("Not saved: invalid TOML: …"), `fs::create_dir_all(parent)`, `rlab_core::util::fs::write_atomic` → "Saved {path}."

## 23. Accounts module (accounts.rs): runs processes itself
- `read_claude_account`: `claude auth status` JSON (`loggedIn`, `email`, `orgName`, `planTier`, `authMethod`, `subscriptionType`). Falls back to `~/.claude.json` `oauthAccount.emailAddress` for the email.
- `read_codex_account`: `codex login status` (stdout+stderr; "not logged in" counts as signed out). Reads `$CODEX_HOME` or `~/.codex/auth.json` and decodes the JWT `id_token` payload with a custom base64url decoder: email and `chatgpt_plan_type` → "ChatGPT {plan}". Falls back to `auth_mode`, then the status line.
- `read_agy_account`: `agy --version`. Signed in if `~/.gemini/antigravity-cli/installation_id` or `settings.json` exists → "Antigravity account", "{version} · managed by Antigravity CLI/IDE".
- `start_claude_login` / `start_codex_login`: spawn `claude auth login` / `codex login` with inherited stdio; the child is never awaited.
- `logout_claude` / `logout_codex`: run `claude auth logout` / `codex logout`; errors include up to 240 chars of stderr.
- Unit tests at accounts.rs:331.

## 24. Appearance and themes (appearance.rs)
- Stored in `rlab_core::project::settings::prefs_path().with_file_name("appearance.json")`. JSON: `{preset, palettes: {preset: {background, surface, text, accent}}, font: 16, zoom: 100, density: 12, radius: 8}`.
- Loaded at startup (an error is shown in the panel). Saved with `rlab_core::util::fs::write_atomic` after every change ("Could not save appearance: …").
- Presets (appearance.rs:34-47): Graphite (default), Nord, Light (the only light-mode theme), High contrast.
- `apply()` (appearance.rs:164): `Theme::change(mode)`, then overrides about 25 tokens derived from the palette with blend formulas. High contrast has special cases. `primary_foreground` is black or white depending on accent lightness > 0.55. Radius clamped 0-18 and scaled.
- `layout()`: `set_rem_size(font clamped 12-24 × zoom 75-150%)`. `padding()` = density 4-24 × scale.
- Panel:
  - preset buttons (switching resyncs the colour inputs and saves);
  - "Font shortcuts: Ctrl+= / Ctrl+- · Ctrl+0 resets";
  - 4 hex inputs (Background, Panel, Text, Accent) plus "Apply colours" ("Enter six hexadecimal digits for each colour."), stored as a per-preset override;
  - steppers with −/+ disabled at the bounds: Font size 12-24 (step 1), UI scale 75-150% (step 5), Spacing 4-24 (step 2), Corner radius 0-18 (step 1);
  - error line.
  - There is no reset-palette control.

## 25. Menus (menus.rs)
- `install()`: key bindings, `cx.set_menus` (macOS system menu bar), `GlobalState` app menus and the in-window `AppMenuBar` (Linux/Windows). Actions are handled on the root div (main.rs:633-635) via `track_focus`.
- File:
  - New Project… → `create.show_new_project()`;
  - Open Project… → folder picker "Open project" → `ws.handle(projects::request_for(folder))` and clears the composer;
  - Settings;
  - Quit → `cx.quit()`.
- Edit: Undo, Redo, Cut, Copy, Paste, Select All (gpui_kit input actions).
- View: Larger Text, Smaller Text, Reset Text Size, Appearance… (opens Settings).
- Workflow:
  - New Plan from Prompt → `create.show_prompt()`;
  - Open Decision Log → switches the inspector tab and invalidates the log;
  - Abandon Workflow → `ws.abandon_workflow()` with no confirmation.
- Agents:
  - Resume All Agents → `ws.resume_all_agents()`, then a notification from `resume_message` (menus.rs:169): "No stopped or ready agents to resume." or "Resumed N agent(s). M more wait because X is at its usage limit.";
  - Stop All Agents → `Stop` to every key of `ws.agents.live`, including the lead and planner, with no confirmation.
- Help: About Assay → notification "Assay {CARGO_PKG_VERSION}: a studio for running coding agents on AI research."

## 26. Keyboard shortcuts (complete list)
- Ctrl/Cmd+= and Ctrl/Cmd+Shift+=: larger text. Ctrl/Cmd+-: smaller text. Ctrl/Cmd+0: reset (main.rs:84-98).
- Ctrl/Cmd+N new project, +O open project, +, settings, +Q quit, +Shift+P new plan (menus.rs:32-48).
- Enter (without Shift) in the chat composer: submit (main.rs:143). Enter in the substep feed input: send or reopen (substep_feed.rs:43).
- Edit actions: gpui_kit input defaults.
- Not wired: Escape anywhere (popovers, menus and the popup close only by clicking outside); Ctrl+Enter to commit (only the placeholder mentions it); Enter in the question popup, the git inputs or the compute form.

## 27. Notifications
- Desktop notification (Linux only), `question_popup::announce` (question_popup.rs:283): `gdbus call --session … org.freedesktop.Notifications.Notify "rlab" 0 "rlab" "{asker} asks" "{question}" [] {} 10000`. Sent once per `request_id` (the `announced` set), called from render. Failure goes to stderr only. On other OSes it does nothing.
- In-window toasts via `window.push_notification` (menus.rs:128, 141).
- Global error bar: `ws.error` with "Dismiss".
- Per-area message lines: `git.message`, `compute.message`, `settings.message`, `appearance.error`, `log_view.error`, `status_bar.settings_error`.

## 28. Tray (tray.rs)
- `host_available()`: on Linux, runs `gdbus call … org.freedesktop.DBus.NameHasOwner org.kde.StatusNotifierWatcher` and checks the output contains "true". Always true on other OSes.
- `create()`: menu "Show rlab" and "Quit"; icon `include_bytes!("../../../assets/brand/rlab-32.rgba")` (32×32 RGBA); tooltip "rlab"; the menu does not open on left click.
- Two std threads, "rlab-tray-menu" and "rlab-tray-icon", forward menu events and left clicks (Show) into the async channel.

## 29. Pickers (pickers.rs)
- `cx.prompt_for_paths`, an asynchronous native dialog. Files mode allows multiple files; Folder mode picks one folder. The confirm button uses the given label.
- Cancelling does nothing. Failure sets `ws.error = "The file picker failed: {err}"`.
- Used by: chat composer attachments, plan prompt attachments, new-project Browse, Open Project.

## 30. Resume banner (resume_banner.rs)
- Shown when `ws.interrupted.pending` is not empty. Headline: "“{title}” was working when Assay closed." or "{n} agents were working when Assay closed."; names joined with " · ".
- "Choose…"/"Hide" expands one row per agent with "Resume" → `ws.resume_interrupted(&[card])`.
- "Dismiss" → `ws.dismiss_interrupted()`. "Resume all" → `ws.resume_interrupted(&all)`.

## 31. Background work and timers
| What | Where | How | Result path |
|---|---|---|---|
| Agent/run wake | main.rs:108 | `async_channel(1)` waker passed to `Workspace::open` | `ws.tick()`, `refresh_status_bar()`, notify |
| 1 s tick | main.rs:121 | `background_executor().timer(1s)` loop | tick + status bar; redraw if changed or agents working |
| Status bar settings | status_bar/mod.rs:87 | 5 s cache, refreshed from the tick on the UI thread | fields on `StatusBar` |
| Runs list | inspect.rs:87 | background spawn, 4 s cache, triggered by render | `inspector.runs` if the timestamp matches |
| Decision log | decision_log_view.rs:44 | sync read in render, 3 s staleness | `log_view.entries` |
| Git network actions | git_view/mod.rs:192 | background spawn, single-flight via `busy` | `git_result` + `refresh_git` |
| GitHub account / repos / sign-in | git_view/account.rs:15,154; publish.rs:241 | background spawns; sign-in in 2 phases | `git.account`, `git.repos`, `git.sign_in_code` |
| Compute reads (slurm, local, kaggle, hf, vpn state/connect, ssh test, files list/tail, cancel job) | compute_view/mod.rs:246 | `in_background` | stored into `ComputePanel` by closure |
| File pickers | pickers.rs:41 | `prompt_for_paths` future | callback on Studio |
| Tray events | tray.rs:62,83 | 2 std threads → `async_channel(16)` | main.rs:757 loop |
| No timers | — | Git and Compute have none; they refresh on open, after actions, or on "Refresh". Review re-reads `latest_record` on every render. | — |

## 32. Places the studio writes files or runs processes itself
**Writes**
- `appearance.json` (appearance.rs:98-102).
- Raw TOML text with `create_dir_all` and `write_atomic` (settings/mod.rs:245-274): `.rlab/rlab.toml` (full config and the project name), `research/targets.toml`, `~/.config/rlab/targets.toml`.
- Direct rlab-core settings saves from UI code:
  - `save_agents`: settings/agents.rs:296, footer_popover/mod.rs:274;
  - `save_prefs`: agents.rs:302, mcp.rs:111;
  - `save_lead_models`: footer_popover/lead.rs:79;
  - `save_checks_enabled`: footer_popover/checker.rs:127, settings/checker.rs:160;
  - `save_primary_checker`: footer_popover/checker.rs:141, settings/checker.rs:177;
  - `save_git`: git_view/history.rs:82.
- `target_edit::save` / `remove` (compute_view/form.rs:262, 285).
- Decision log entry after a commit (git_view/changes.rs:293).
- Git operations called directly from the UI: `init_if_needed`, `stage`, `unstage`, `discard`, `commit`, `commit_everything`, `set_remote`, `github::remove_remote`, `sync`, `pull`, `push`, `fetch`, `create_github_repo`, `github::start_sign_in` / `finish` / `sign_out`.
- Graph positions go through `rlab_app::graph::save_positions` / `clear_positions`, which is already in rlab-app.

**Process spawns written in the studio**
- `gdbus` (question_popup.rs:288; tray.rs:23).
- `claude auth status|login|logout`, `codex login status|login|logout`, `agy --version` (accounts.rs:69, 136, 211, 264, 275).

**Process spawns indirectly through rlab-core calls made by the UI**
- `git`, `gh`, `ssh` (compute `ssh`, slurm snapshot, `files::list` / `tail` / `cancel_job`), nvidia-smi (local snapshot), the kaggle CLI, VPN state and connect.
- `cx.open_url` (GitHub, Kaggle, HF, device page) and `cx.open_with_system` (decision log).

**Synchronous reads on the UI thread**
- Status-bar settings every 5 s (including `~/.codex/config.toml` and AGY settings).
- `latest_record` on every Review render; `decision_log::read`; git status, log and diff; targets load.
- The whole settings-dialog load, including 3 CLI runs and reads of `~/.claude.json`, `~/.codex/auth.json` and `~/.gemini/...`.

**Environment**: PATH changed in `extend_path`; HOME and CODEX_HOME read.

## 33. Quirks to decide on during the port
- "Ctrl+Enter to commit" placeholder with no handler (git_view/mod.rs:73).
- The StartSweep button can never show (agent.rs:74).
- FlowNode state shown with Debug formatting (main.rs:468).
- No confirmation for Abandon Workflow, Stop All Agents, Discard plan, Remove remote or Approve.
- Saving Compute targets in Settings leaves the Compute tab stale. Saving in the Core checker tab doesn't invalidate the status bar.
- View > Appearance… doesn't select the Appearance tab.
- None of these are persisted: panel collapse, inspector tab, the question popup's "Later" set, the selected Compute item.

## 34. Logic living in the UI crate (move to rlab-app before or during the port)
1. **accounts.rs, whole file**: CLI auth parsing, JWT/base64url decoding, login/logout spawns. Move to `rlab_app::accounts`.
2. **Settings persistence and validation**:
   - `save_toml` / `read_optional` (settings/mod.rs:245-283);
   - the project-name rewrite flow (settings/project.rs:88);
   - `save_agent_settings` (settings/agents.rs:271): validation, the `shared_error` guard, the two-file save order;
   - `agent_settings_for_edit` / `save_work_settings` (footer_popover/mod.rs:253-279);
   - `apply_work_model` / `apply_lead_model`, which save and then pick SwitchModel vs SwitchBackendModel (footer_popover/work.rs:119, lead.rs:67);
   - effort save + SwitchEffort (work.rs:175);
   - the checker backend-switch model rule (footer_popover/checker.rs:118).
3. **MCP**: `validate_servers` and the `session_config` preview (settings/mcp.rs:19, 77). This should come from what rlab-app actually builds for sessions.
4. **Model catalogues**: `CODEX_MODELS` / `AGY_MODELS` / `model_presets` (footer_popover/mod.rs:22-52); MAX_SESSIONS_LIMIT = 8 (settings/agents.rs:16).
5. **Footer derivations**: `CheckerSummary::read`, `model_label`, `unverified_default` (status_bar/checker.rs); `agent_badge`, `work_summary`, `backend_to_start`, `backend_badge`, `live_model`, `configured_model` (status_bar/badge.rs); `work_detail` (status_bar/mod.rs:207); `usage_summary`.
6. **Messaging rules**: the submit matrix and pending-request routing (agent.rs:194-230). The "Send if running else StartWith" pattern is repeated at plan_review.rs:375, substep_feed.rs:356, git_view/changes.rs:320; it should become one `Workspace::message(card, text)`. Also `chat_target` (agent.rs:16).
7. **Prompts and strings with behaviour**: SETTLED_NOTE / CHECKING_NOTE appended to notes (substep_feed.rs:19-25, 351-355); the skip-check reason text (substep_feed.rs:314); LEAD_COMMIT_REQUEST (git_view/changes.rs:17).
8. **Substep display state machine**: `settled_card` / `substep_status_card` (substep_feed/status.rs); the "settled" rule hiding Start/Stop (substep_feed.rs:177); the reopen eligibility rule; activity hints (activity.rs:29).
9. **Activity aggregation**: `activity_rows` ordering (activity_menu.rs:31); `agent_title` (resume_banner.rs:116); `jump_to_agent`.
10. **Questions**: `waiting_questions` (question_popup.rs:47), "(Recommended)" parsing, answer precedence, `announce()` (switch to the Tauri notification plugin).
11. **Git workflow**: staged-or-everything commit plus the decision-log write (git_view/changes.rs:269-310); `is_record` (changes.rs:22); snapshot assembly (git_view/mod.rs:95); `sync_note` wording (repository.rs:175); publish/connect URL building (publish.rs:209).
12. **Inspector data shaping**: `run_rows` (inspect.rs:54) and the Review verdict reading and formatting (inspect.rs:241).
13. **Compute orchestration**: `reload_targets` and the project-file set (mod.rs:121); `same_cluster` / sibling host parsing (mod.rs:165, slurm.rs:255); `target_status` and `local_status` summaries (list.rs:140-179); job-to-card matching by name prefix (jobs.rs:84); `save_target_form` (field mapping, cpus parse, rename/move removing the old entry) (form.rs:217); `remote_path` (remote_files.rs:215); `Scope`, `scope_of`, `scope_path` (vpn.rs:93-106); `VpnFields` → `Vpn`; `ensure_loaded` policy.
14. **ETA**: assumption lines and row sorting (footer_popover/eta.rs:38, 54).
15. **Bulk actions**: `resume_message` (menus.rs:169); the Stop All loop (menus.rs:132) should become `Workspace::stop_all`.
16. **Validation**: `create_project` (create.rs:282); `create_plan` empty check (create.rs:268); `is_image` (agent.rs:375).
17. **Startup**: `extend_path` (main.rs:687). The Tauri app needs the same PATH fix.
18. **Polling policy**: decision log 3 s, runs 4 s, status bar 5 s. Move it into rlab-app as events or snapshots so the Svelte side subscribes instead of polling disk.
19. **Appearance**: the prefs schema and file (appearance.rs). It can stay UI-side, but rlab-app or a Tauri store should own the file. Its theme-token derivation becomes CSS variables.
20. **Drop**: tray host detection with `gdbus` (tray.rs:21); Tauri provides its own tray.
