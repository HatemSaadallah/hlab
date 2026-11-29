<p align="center">
  <img src="assets/brand/rlab.svg" alt="rlab logo" width="128" height="128">
</p>

<h1 align="center">rlab</h1>

<p align="center">
  <strong>A desktop studio for running coding agents on AI research.</strong><br>
  Plan from one prompt, run the work in parallel, check every result, and present it.
</p>

<p align="center">
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-b7410e?logo=rust&logoColor=white">
  <img alt="Linux" src="https://img.shields.io/badge/platform-Linux-2f6f8f?logo=linux&logoColor=white">
  <img alt="MIT licence" src="https://img.shields.io/badge/licence-MIT-3b8a6e">
  <img alt="Early development" src="https://img.shields.io/badge/status-early%20development-c99a2e">
</p>

rlab is a desktop studio, written in Rust, for running coding agents on AI research work:
experiments, fine-tuning, evaluation, data preparation and papers.

Work starts from one prompt and is organized as major steps with actionable substeps.
Substeps declare their dependencies: independent work can run concurrently, while dependent
work waits for its prerequisites. Each substep is checked independently, and its activity
is recorded in plain files in the research repo. Contributors and coding agents should read
the [decision log](docs/decision-log.md) for product direction and current implementation
assumptions before changing workflow behavior.


![rlab studio](docs/studio.png)

![Runs tab](docs/studio-runs.png)

## Start a project

```sh
npm --prefix crates/rlab-desktop/ui ci
npm --prefix crates/rlab-desktop/ui run build
CARGO_INCREMENTAL=0 cargo build --release --features rlab-desktop/custom-protocol
./target/release/rlab init ~/research/my-study      # uv Python package, research/ folders, rules
./target/release/rlab-desktop ~/research/my-study   # Tauri 2 + Svelte 5 desktop app
# or: ./target/release/rlab-desktop examples/demo
```

`rlab init` creates a `src/` uv package (Pydantic config loader, metrics writer, tests),
`research/rlab.toml`, and the project rules skill. Your rule packs live in
`~/.config/rlab/rules/`; the first run fills `my-rules.md` from the Python and
working-style sections of `~/.codex/AGENTS.md`.

## How work flows

1. **Plan from prompt** drafts a workflow with major steps, substeps and dependencies.
   Review it, request revisions in the planner chat, and explicitly approve it before work
   starts.
2. rlab starts ready substeps concurrently up to the project's `[agents] max_sessions`
   limit. A substep only becomes ready after all of its declared dependencies pass.
   Each substep agent calls `complete_step` when done; rlab checks required files and gates,
   then an independent checker reviews it.
3. Decisions that belong to you (budget, metric, base model, dataset, licence) come up
   as questions in the agent panel. Tools that need permission ask you there too.
4. `rlab check <task>` (or the studio, which runs it automatically) asks Codex, Claude or
   your own command to review each substep read-only. A pass unblocks dependent work; a
   failure sends that substep back with findings in `research/checks/<task>/NNN.md`.
5. Every step, message, tool call, file, answer, gate and verdict is appended to that
   substep's trace in `research/traces/`.

If your plan's usage limit runs out, the agent panel offers to switch model, switch the
session to an API key (billed, stored outside the project), or snooze until the limit
resets.

### Commands

| Command | What it does |
|---|---|
| `rlab init [dir]` | Set up a research project |
| `rlab new <kind> "<title>" [--parent <sweep>]` | Create a standalone task (legacy/CLI) |
| `rlab run <task> [--smoke] [--target <name>]` | Start `run.sh` detached, locally, over SSH or on Slurm |
| `rlab runs <task>` / `rlab logs <task> <run>` / `rlab cancel <task> <run>` | Follow runs |
| `rlab metrics summary <task> <run>` | Last, min and max of every metric |
| `rlab metrics ci <task> --metric m` | Mean, std and bootstrap 95% CI across runs |
| `rlab metrics aggregate <sweep> --metric m` | Mean ± std per child task |
| `rlab data hash <files>` / `rlab data split-check <files>` | Data card hashes; split overlap |
| `rlab vram-estimate --params 1.1e9 --method qlora` | Will it fit on the GPU? |
| `rlab budget show|set <task> [hours]` | GPU-hour budget (agents need your approval to set it) |
| `rlab env` | What a run records about the environment |
| `rlab targets list|test <name>` | Compute targets from `~/.config/rlab/targets.toml` |
| `rlab rules list|sync` | Rule packs for the project |
| `rlab check <task>` | Run the checker |

### Safeguards against known research-agent failures

Recent work on AI research agents (2025-2026) reports agents that cherry-pick seeds,
quote numbers from the wrong run, peek at test data, substitute synthetic data when real
data is missing, and overclaim. rlab answers these mechanically where it can:

- The workflow is approved by you before execution; the lint gate refuses a task if
  frozen files change.
- Results are `claims:` that rlab recomputes from the run's metrics. Citing one run while
  other runs used the same config is refused as cherry-picking.
- Every run is recorded with its config hash and environment; the checker sees all of
  them, including failed ones, along with the trace and the frozen plan.
- The agent can report a task as blocked instead of improvising around missing data.
- GPU-hour budgets warn at 50% and 90% and stop new runs when used up; only you extend them.
- Research subagents (data auditor, eval runner, literature reviewer, VRAM planner, code
  reviewer) are available to task agents.

### Checker settings (`research/rlab.toml`)

```toml
[check]
checkers = ["codex"]   # several checkers can review the same card
policy = "all"         # all | any | majority

[checkers.codex]
backend = "codex"      # codex | claude | command
model = "gpt-5.5"      # optional
rubric = "research/checkers/strict.md"   # optional extra instructions
```

## Layout

```
crates/
  rlab-core/src/        the library everything else uses
    project/            Project, cards, playbooks, traces, flows, scaffold, settings, rules
    workflow/           completing steps and their gates; claims; the code gate
    agent/              Claude Code in stream-json mode: protocol, sessions, prompt, subagents
    checker/            the independent checker (Checker trait: Codex, Claude, command)
    runs/               runs and targets (Runner trait: local, SSH, Slurm), metrics, budgets, GPU, VRAM
    data/               Hugging Face and Kaggle (HubClient trait), the table loader, data checks
    deck/               presentation briefs, slide parsing and rendering
    git.rs  error.rs
  rlab-app/src/         shared workspace state, jobs, accounts and appearance logic
  rlab-cli/src/         the `rlab` command and `rlab mcp` (the agent's tools)
  rlab-desktop/         the Tauri 2 + Svelte 5 desktop app (`src/` Rust IPC, `ui/` Svelte frontend)
  rlab-gui/src/         older egui prototype (excluded from workspace)
  egui_term/            vendored terminal widget (MIT, from Harzu/egui_term)
assets/                 playbooks, rule packs, project template, prompts, fonts, deck renderer
docs/design.md          the studio's design system
```

## In the studio

- **Desktop app:** `rlab-desktop` is the Tauri 2 + Svelte 5 desktop app for prompt-first
  planning, workflow graph, agent chat, history/runs/review, Source Control, compute targets,
  settings and appearance.
- **Projects:** create or open from the project menu or the welcome screen; recent projects are remembered.
- **Plan from prompt:** describe the task once, optionally attach local files or images for context, and generate major steps, substeps and their dependency graph. Review it, ask the planner for changes in chat, and explicitly approve it before execution starts. Independent substeps can run concurrently.
- **Agent chat:** send text or links, or use **Attach files** to include local files and images. Attachments are passed as local paths for the agent to read.
- **Settings:** open the Settings modal for the Claude/Codex/AGY core agent, Codex/Claude/custom-command checker and optional checker model, Claude MCP servers, project config, compute targets, and appearance. Claude, Codex, and AGY authentication can be checked, started, and logged out there. Project display names are saved as `[project].name` in `research/rlab.toml` without renaming the folder.
- **Claude usage limits:** circular indicators show reported five-hour and seven-day utilization; reset times use your local timezone. When the limit is reached, choose snooze, another model, or an API key. Usage appears after a Claude session reports it.
- **Window and tray:** closing the window minimizes rlab to the system tray. Use the tray icon to restore the window or choose **Quit** to exit.
- **Appearance:** adjust the theme and font scaling in Settings → Appearance, or use `Ctrl+=` / `Ctrl+-` to resize and `Ctrl+0` to reset (use `Cmd` instead of `Ctrl` on macOS).

## Install on Linux

```sh
./scripts/install-linux.sh              # release build, installed for your user (no sudo)
./scripts/install-linux.sh --uninstall  # remove exactly what it installed
```

The script builds the Svelte UI and Rust binaries in release mode and installs `rlab` and
`rlab-desktop` into `~/.local/bin`, the desktop entry into `~/.local/share/applications`,
and the icon into `~/.local/share/icons/hicolor`. rlab then appears in your application menu.

Without building: download `rlab-<version>-linux-x86_64.tar.gz` from the **Releases**
page, unpack it and run its `./install.sh` (same places, no sudo; `--uninstall` removes
it). Both kinds of install in `~/.local` update themselves (see Updates below).

**Build dependencies** (Debian and Ubuntu package names, plus Node.js 20+):

```sh
sudo apt install build-essential pkg-config libssl-dev libdbus-1-dev libwayland-dev \
  libgtk-3-dev libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev
```

**At run time** rlab uses the `claude` CLI (signed in with your subscription, or an API key
per project), `codex` for the default checker, `uv` for Python projects, and the desktop
portal (`xdg-desktop-portal`) for file dialogs.

## Install on Debian and Ubuntu

Download `rlab_<version>_amd64.deb` from the repository's **Releases** page and install it
with apt, which also installs the libraries rlab needs (WebKitGTK 4.1, GTK 3, libsoup 3)
and recommends git, OpenSSH and rsync. It needs Debian 12, Ubuntu 22.04 or newer:

```sh
sudo apt install ./rlab_<version>_amd64.deb
```

To remove it: `sudo apt remove rlab`.

## Install on Fedora

Download `rlab-<version>-1.x86_64.rpm` from the repository's **Releases** page and install
it with dnf, which also installs the libraries rlab needs (WebKitGTK, GTK 3) and recommends
git, OpenSSH and rsync:

```sh
sudo dnf install ./rlab-<version>-1.x86_64.rpm
```

It works on other RPM-based distributions with the same libraries. To remove it:
`sudo dnf remove rlab`.

## Install on Arch Linux

Download `rlab-<version>-1-x86_64.pkg.tar.zst` from the repository's **Releases** page and
install it with pacman, which also installs WebKitGTK and the other libraries it needs
(git, OpenSSH, rsync and the tray library are optional):

```sh
sudo pacman -U ./rlab-<version>-1-x86_64.pkg.tar.zst
```

To remove it: `sudo pacman -R rlab`.

## Install the Linux AppImage

Download `rlab-<version>-linux-x86_64.AppImage` from the repository's **Releases** page,
make it executable (`chmod +x rlab-*.AppImage`) and run it. It needs WebKitGTK 4.1 like
the packages above. Keep it where you can write to it (your home folder): rlab replaces
the file itself when it updates.

## Install on macOS and Windows

Download the latest build from the repository's **Releases** page:

- **macOS** (Apple silicon): open `rlab-<version>-macos-aarch64.dmg` and drag rlab into
  Applications. The app is not signed by Apple yet, so the first time, right-click it and
  choose **Open**, or run `xattr -dr com.apple.quarantine /Applications/rlab.app`.
- **Windows**: run `rlab-<version>-windows-x86_64-setup.exe` (installs for your user and
  puts the `rlab` CLI on your PATH), or unpack the portable `.zip`. Agents run project
  scripts with `bash`, so install [Git for Windows](https://git-scm.com/download/win).
  If you installed 0.3.0 or earlier with the old setup program, uninstall it first
  (Settings → Apps → rlab): the new one installs elsewhere and updates itself.

## Updates

rlab looks for a new version at startup and every 6 hours. When there is one, the top bar
shows **Update to X.Y.Z**; click it for the release notes. Settings → Updates has two
switches, **Check for updates** and **Install updates automatically** (both on), and
**Check now**. Every download is checked against rlab's release key before it is
installed, and installs never happen while an agent is working: rlab waits until they
finish, or installs when you quit. What happens depends on how rlab was installed:

| Installed as | Update |
| --- | --- |
| macOS app (`.dmg`) | Replaced in the background; restart rlab to use it. |
| Windows setup program | Installs and reopens rlab when no agent is working. |
| AppImage | The file is replaced; restart rlab to use it. |
| `install.sh` or `scripts/install-linux.sh` (`~/.local`) | rlab runs the new release's `install.sh` for you, no sudo; restart to use it. |
| `.deb`, `.rpm`, Arch package | Downloaded in the background. **Install** opens the system password prompt (pkexec); without it, rlab shows the `sudo apt/dnf/pacman` command and the downloaded file. |
| Windows `.zip`, or a build run from its folder | rlab says a new version exists and links to the download page. |

## Releases

`.github/workflows/release.yml` builds Linux (`.tar.gz` and AppImage), Debian and Ubuntu
(`.deb`), Fedora (`.rpm`), Arch Linux (`.pkg.tar.zst`), macOS (`.dmg`, built by Tauri's
bundler) and Windows (Tauri's NSIS setup program and a `.zip`). Each Linux package is
installed and started on its own distribution (a Debian, Fedora and Arch container) before
anything is published. The workflow publishes them as a GitHub Release when a version tag
is pushed:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

Before tagging, set the version in `crates/rlab-desktop/Cargo.toml` and
`crates/rlab-desktop/tauri.conf.json` (the workflow refuses a tag that differs) and write a
`## <version>` section in `CHANGELOG.md`: it becomes the release text and the notes rlab
shows with the update (the workflow refuses a release without it). The release also
carries `latest.json`, the update manifest rlab checks, and a `.sig` signature for every
file rlab can update from. They are signed with the minisign key in the
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets; its public half
is in `tauri.conf.json`.

Running the workflow by hand from the Actions tab builds the same files as downloadable
artifacts without making a release. Locally, `scripts/package-linux.sh`,
`scripts/package-deb.sh` (needs `dpkg-dev`), `scripts/package-rpm.sh` (needs `rpmbuild`),
`scripts/package-arch.sh` (on Arch, from the tarball), `scripts/package-appimage.sh`,
`scripts/package-macos.sh` and `scripts/package-windows.ps1` produce the same packages in
`dist/`; the last three need the signing key in those two environment variables.

## Build from source

```sh
npm --prefix crates/rlab-desktop/ui ci
npm --prefix crates/rlab-desktop/ui run build
CARGO_INCREMENTAL=0 cargo build --release --features rlab-desktop/custom-protocol   # binaries in target/release
CARGO_INCREMENTAL=0 cargo test --workspace
./scripts/render-icons.sh                   # after editing assets/brand/rlab.svg
```

Licence: MIT.
