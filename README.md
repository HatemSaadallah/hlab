<p align="center">
  <img src="assets/brand/hlab.svg" alt="hlab logo" width="112" height="112">
</p>

<h1 align="center">hlab</h1>

<p align="center">
  <strong>A desktop studio where coding agents do your AI research, and every result is checked before it counts.</strong><br>
  Plan a study from one prompt, run it on your laptop, a Slurm cluster or Hugging Face, and write it up with numbers you can trust.
</p>

<p align="center">
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-b7410e?logo=rust&logoColor=white">
  <img alt="Tauri 2 and Svelte 5" src="https://img.shields.io/badge/Tauri%202-Svelte%205-24c8db?logo=tauri&logoColor=white">
  <img alt="Linux, macOS, Windows" src="https://img.shields.io/badge/platforms-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-2f6f8f">
  <img alt="MIT licence" src="https://img.shields.io/badge/licence-MIT-3b8a6e">
</p>

<p align="center"><img src="docs/images/workflow.png" alt="hlab: the workflow graph, a working substep and the project chat" width="900"></p>

## Why hlab

Coding agents can now write and run research code, but published evaluations keep finding
the same failures: invented numbers after a crash, results taken from the wrong run,
cherry-picked seeds, test data used for tuning. hlab lets agents do the work and makes
those failures hard to slip through:

- **You approve the plan.** A study starts as a workflow of steps with dependencies that
  you review, change and approve. Independent steps run in parallel; dependent ones wait.
- **Every step is checked independently.** Mechanical gates (files, frozen configs,
  recomputed claims, code checks) run first, then a separate checker agent reviews the
  work read-only. Only a pass lets dependent work start.
- **Numbers are traceable.** Results are claims hlab recomputes from a run's metrics.
  Each finished run is fingerprinted, so metrics edited afterwards back nothing, and your
  thesis or paper takes its numbers from checked claims through LaTeX macros.
- **Everything is on the record.** Every message, tool call, file, run, gate, verdict and
  decision is written to plain files in your repository and committed as steps finish.

## What it looks like

| | |
|---|---|
| <img src="docs/images/plan-review.png" alt="Reviewing a proposed workflow"><br>**Plan from a prompt.** Review the proposed steps, leave notes, approve. | <img src="docs/images/revision.png" alt="Reviewing a change to a running workflow"><br>**Change course mid-study.** A revision shows what is kept, redone, replaced or out of date. |
| <img src="docs/images/runs.png" alt="Runs with per-layer metrics and charts"><br>**Follow runs.** Live metrics, charts per layer, the code and GPU each run used. | <img src="docs/images/fingerprint.png" alt="A run whose files changed after it ended"><br>**Catch tampering.** A run whose outputs changed after it ended backs no claim until you accept it. |
| <img src="docs/images/compute-cluster.png" alt="A Slurm cluster in the Compute tab"><br>**Use your compute.** Slurm clusters behind their own VPN, SSH servers, this computer: free GPUs, your jobs, queue waits. | <img src="docs/images/selection.png" alt="Several substeps selected with a right-click menu"><br>**Work at scale.** Select several steps and start, stop or move them between agents at once. |

## Features

- **Agents:** Claude Code, Codex and Google's AGY, chosen per step, with usage limits
  tracked and a fallback to another backend when one runs out. Change an agent's model
  while it works. Agents ask you when a decision is yours (budget, metric, data, licence).
- **Skills per role:** pick which installed skills (for example superpowers) the lead,
  planners, step agents and the checker get.
- **Compute:** this computer, SSH servers and Slurm clusters (each with its own VPN, one
  shared login per host, a queue for when your job limit is full), and **Hugging Face
  Jobs** with spending rules: a default GPU, ask before runs above an amount, a hard stop.
- **Research integrity:** pre-registered configs, recomputed claims, cherry-picking
  checks, run fingerprints, GPU-hour budgets, `hlab claims export` for LaTeX and
  `hlab package` for a reproducibility archive with a filled-in checklist.
- **Studio:** workflow graph and board, per-step ETAs, timeline, runs with charts,
  review, git (commit, push, publish), decision log, project chat with the lead, open any
  file in VS Code or Cursor, light and dark themes, automatic updates on every platform.

## Quick start

```sh
hlab init ~/research/my-study     # a uv Python project with research/ folders and rules
hlab-desktop ~/research/my-study  # or open the folder from hlab's welcome screen
```

Then press **Plan from prompt**, describe what you want to find out, review the plan and
approve it. Agents start on the steps that are ready, ask you when they need you, and the
checker reviews each step as it finishes. The command-line tool is `hlab`; the desktop app
is hlab (`hlab-desktop`).

## Install

Download a package from the [Releases](https://github.com/HatemSaadallah/hlab/releases)
page, or build from source.

### Linux (from source, for your user)

```sh
./scripts/install-linux.sh              # release build, installed for your user (no sudo)
./scripts/install-linux.sh --uninstall  # remove exactly what it installed
```

The script builds the Svelte UI and Rust binaries in release mode and installs `hlab` and
`hlab-desktop` into `~/.local/bin`, the desktop entry into `~/.local/share/applications`,
and the icon into `~/.local/share/icons/hicolor`. hlab then appears in your application menu.

Without building: download `hlab-<version>-linux-x86_64.tar.gz` from the **Releases**
page, unpack it and run its `./install.sh` (same places, no sudo; `--uninstall` removes
it). Both kinds of install in `~/.local` update themselves (see Updates below).

**Build dependencies** (Debian and Ubuntu package names, plus Node.js 20+):

```sh
sudo apt install build-essential pkg-config libssl-dev libdbus-1-dev libwayland-dev \
  libgtk-3-dev libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev
```

**At run time** hlab uses the `claude` CLI (signed in with your subscription, or an API key
per project), `codex` for the default checker, `uv` for Python projects, and the desktop
portal (`xdg-desktop-portal`) for file dialogs.

### Debian and Ubuntu

Download `hlab_<version>_amd64.deb` from the repository's **Releases** page and install it
with apt, which also installs the libraries hlab needs (WebKitGTK 4.1, GTK 3, libsoup 3)
and recommends git, OpenSSH and rsync. It needs Debian 12, Ubuntu 22.04 or newer:

```sh
sudo apt install ./hlab_<version>_amd64.deb
```

To remove it: `sudo apt remove hlab`.

### Fedora

Download `hlab-<version>-1.x86_64.rpm` from the repository's **Releases** page and install
it with dnf, which also installs the libraries hlab needs (WebKitGTK, GTK 3) and recommends
git, OpenSSH and rsync:

```sh
sudo dnf install ./hlab-<version>-1.x86_64.rpm
```

It works on other RPM-based distributions with the same libraries. To remove it:
`sudo dnf remove hlab`.

### Arch Linux

Download `hlab-<version>-1-x86_64.pkg.tar.zst` from the repository's **Releases** page and
install it with pacman, which also installs WebKitGTK and the other libraries it needs
(git, OpenSSH, rsync and the tray library are optional):

```sh
sudo pacman -U ./hlab-<version>-1-x86_64.pkg.tar.zst
```

To remove it: `sudo pacman -R hlab`.

### Linux AppImage

Download `hlab-<version>-linux-x86_64.AppImage` from the repository's **Releases** page,
make it executable (`chmod +x hlab-*.AppImage`) and run it. It needs WebKitGTK 4.1 like
the packages above. Keep it where you can write to it (your home folder): hlab replaces
the file itself when it updates.

### macOS and Windows

Download the latest build from the repository's **Releases** page:

- **macOS** (Apple silicon): open `hlab-<version>-macos-aarch64.dmg` and drag hlab into
  Applications. The app is not signed by Apple yet, so the first time, right-click it and
  choose **Open**, or run `xattr -dr com.apple.quarantine /Applications/hlab.app`.
- **Windows**: run `hlab-<version>-windows-x86_64-setup.exe` (installs for your user and
  puts the `hlab` CLI on your PATH), or unpack the portable `.zip`. Agents run project
  scripts with `bash`, so install [Git for Windows](https://git-scm.com/download/win).
  If you installed 0.3.0 or earlier with the old setup program, uninstall it first
  (Settings → Apps → hlab): the new one installs elsewhere and updates itself.

### Windows (from source, for your user)

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1            # release build, installed for your user
powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1 -Uninstall # remove what it installed
```

The script builds the Svelte UI and Rust binaries in release mode (needs Rust with Visual
Studio C++ Build Tools and Node.js 20+), installs `hlab.exe` and `hlab-desktop.exe` into
`%LOCALAPPDATA%\hlab`, adds that folder to your user `PATH`, and creates a `hlab` Start
Menu shortcut.

### Updates

hlab looks for a new version at startup and every 6 hours. When there is one, the top bar
shows **Update to X.Y.Z**; click it for the release notes. Settings → Updates has two
switches, **Check for updates** and **Install updates automatically** (both on), and
**Check now**. Every download is checked against hlab's release key before it is
installed, and installs never happen while an agent is working: hlab waits until they
finish, or installs when you quit. What happens depends on how hlab was installed:

| Installed as | Update |
| --- | --- |
| macOS app (`.dmg`) | Replaced in the background; restart hlab to use it. |
| Windows setup program | Installs and reopens hlab when no agent is working. |
| AppImage | The file is replaced; restart hlab to use it. |
| `install.sh` or `scripts/install-linux.sh` (`~/.local`) | hlab runs the new release's `install.sh` for you, no sudo; restart to use it. |
| `.deb`, `.rpm`, Arch package | Downloaded in the background. **Install** opens the system password prompt (pkexec); without it, hlab shows the `sudo apt/dnf/pacman` command and the downloaded file. |
| Windows `.zip`, or a build run from its folder | hlab says a new version exists and links to the download page. |


### Releases

`.github/workflows/release.yml` builds Linux (`.tar.gz` and AppImage), Debian and Ubuntu
(`.deb`), Fedora (`.rpm`), Arch Linux (`.pkg.tar.zst`), macOS (`.dmg`, built by Tauri's
bundler) and Windows (Tauri's NSIS setup program and a `.zip`). Each Linux package is
installed and started on its own distribution (a Debian, Fedora and Arch container) before
anything is published. The workflow publishes them as a GitHub Release when a version tag
is pushed:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

Before tagging, set the version in `crates/hlab-desktop/Cargo.toml` and
`crates/hlab-desktop/tauri.conf.json` (the workflow refuses a tag that differs) and write a
`## <version>` section in `CHANGELOG.md`: it becomes the release text and the notes hlab
shows with the update (the workflow refuses a release without it). The release also
carries `latest.json`, the update manifest hlab checks, and a `.sig` signature for every
file hlab can update from. They are signed with the minisign key in the
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets; its public half
is in `tauri.conf.json`.

Running the workflow by hand from the Actions tab builds the same files as downloadable
artifacts without making a release. Locally, `scripts/package-linux.sh`,
`scripts/package-deb.sh` (needs `dpkg-dev`), `scripts/package-rpm.sh` (needs `rpmbuild`),
`scripts/package-arch.sh` (on Arch, from the tarball), `scripts/package-appimage.sh`,
`scripts/package-macos.sh` and `scripts/package-windows.ps1` produce the same packages in
`dist/`; the last three need the signing key in those two environment variables.


### Build from source

```sh
npm --prefix crates/hlab-desktop/ui ci
npm --prefix crates/hlab-desktop/ui run build
CARGO_INCREMENTAL=0 cargo build --release --features hlab-desktop/custom-protocol   # binaries in target/release
CARGO_INCREMENTAL=0 cargo test --workspace
./scripts/render-icons.sh                   # after editing assets/brand/hlab.svg
```

Licence: MIT.

## Reference

<details>
<summary><strong>How work flows</strong></summary>

1. **Plan from prompt** drafts a workflow with major steps, substeps and dependencies.
   Review it, request revisions in the planner chat, and explicitly approve it before work
   starts.
2. hlab starts ready substeps concurrently up to the project's `[agents] max_sessions`
   limit. A substep only becomes ready after all of its declared dependencies pass.
   Each substep agent calls `complete_step` when done; hlab checks required files and gates,
   then an independent checker reviews it.
3. Decisions that belong to you (budget, metric, base model, dataset, licence) come up
   as questions in the agent panel. Tools that need permission ask you there too.
4. `hlab check <task>` (or the studio, which runs it automatically) asks Codex, Claude or
   your own command to review each substep read-only. A pass unblocks dependent work; a
   failure sends that substep back with findings in `research/checks/<task>/NNN.md`.
5. Every step, message, tool call, file, answer, gate and verdict is appended to that
   substep's trace in `research/traces/`.

If your plan's usage limit runs out, the agent panel offers to switch model, switch the
session to an API key (billed, stored outside the project), or snooze until the limit
resets.


</details>

<details>
<summary><strong>Commands</strong></summary>

| Command | What it does |
|---|---|
| `hlab init [dir]` | Set up a research project |
| `hlab run <task> [--smoke] [--target <name>]` | Start `run.sh` detached: locally, over SSH, on Slurm, or `--target hf` on Hugging Face Jobs (`--flavor`, `--max-hours`, `--approved`) |
| `hlab runs <task>` / `hlab logs <task> <run>` / `hlab cancel <task> <run>` | Follow runs |
| `hlab metrics summary <task> <run>` | Last, min and max of every metric |
| `hlab metrics ci <task> --metric m` | Mean, std and bootstrap 95% CI across runs |
| `hlab metrics aggregate <sweep> --metric m` | Mean ± std per child task |
| `hlab claims export [--format tex\|json] [--out file]` | Checked claims as LaTeX macros (`\hlabclaim{card}{claim}`) or JSON |
| `hlab package [--out file.tar.gz]` | A reproducibility archive: code, runs, claims and a report |
| `hlab data hash <files>` / `hlab data split-check <files>` | Data card hashes; split overlap |
| `hlab vram-estimate --params 1.1e9 --method qlora` | Will it fit on the GPU? |
| `hlab budget show\|set <task> [hours]` | GPU-hour budget (agents need your approval to set it) |
| `hlab targets list\|test <name>` | Compute targets from `~/.config/hlab/targets.toml` |
| `hlab rules list\|sync` | Rule packs for the project |
| `hlab check <task>` | Run the checker |

</details>

<details>
<summary><strong>Safeguards against known research-agent failures</strong></summary>

Recent work on AI research agents (2025-2026) reports agents that cherry-pick seeds,
quote numbers from the wrong run, peek at test data, substitute synthetic data when real
data is missing, and overclaim. hlab answers these mechanically where it can:

- The workflow is approved by you before execution; the lint gate refuses a task if
  frozen files change.
- Results are `claims:` that hlab recomputes from the run's metrics. Citing one run while
  other runs used the same config is refused as cherry-picking.
- Every run is recorded with its config hash and environment; the checker sees all of
  them, including failed ones, along with the trace and the frozen plan.
- The agent can report a task as blocked instead of improvising around missing data.
- GPU-hour budgets warn at 50% and 90% and stop new runs when used up; only you extend them.
- Research subagents (data auditor, eval runner, literature reviewer, VRAM planner, code
  reviewer) are available to task agents.


#### Checker settings (`research/hlab.toml`)

```toml
[check]
checkers = ["codex"]   # several checkers can review the same card
policy = "all"         # all | any | majority

[checkers.codex]
backend = "codex"      # codex | claude | command
model = "gpt-5.5"      # optional
rubric = "research/checkers/strict.md"   # optional extra instructions
```


</details>

<details>
<summary><strong>Project layout</strong></summary>

```
crates/
  hlab-core/      the library: projects, cards, playbooks, traces, workflow and gates,
                  claims, checker, runs and targets (local, SSH, Slurm, Hugging Face),
                  fingerprints, packages, agents (Claude Code, Codex, AGY), git
  hlab-app/       the studio's state and behaviour, independent of the UI
  hlab-cli/       the `hlab` command and `hlab mcp` (the agents' tools)
  hlab-desktop/   the Tauri 2 + Svelte 5 desktop app (src/ Rust commands, ui/ Svelte)
assets/           playbooks, rule packs, project template, agent prompts, fonts, deck renderer
docs/             decision log, roadmap, design system, desktop architecture
```

</details>

## Contributing

Read [the decision log](docs/decision-log.md) for product direction and the assumptions
current behaviour rests on, and [the roadmap](docs/roadmap.md) for what comes next.
`docs/desktop-port.md` lists the checks every change runs (Rust tests and clippy, Svelte
type checks, unit tests and Playwright).

## Licence

[MIT](LICENSE)
