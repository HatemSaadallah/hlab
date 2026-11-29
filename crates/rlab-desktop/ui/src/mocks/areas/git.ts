// A fake repository for the Git tab. `?git=<scenario>` picks the starting point:
// connected (default), unpublished, not-a-repo, signed-out, no-cli, clean, records-only
// (only Assay's records changed) or staged-new (a staged new file and a staged rename).
// Network actions take a moment and show as busy, like the real ones.
import type {
  AccountNotice,
  AccountStatus,
  Busy,
  ChangeRow,
  CommitRow,
  DiscardPrompt,
  CommitScope,
  DiffLine,
  DiffView,
  GitAction,
  GitOverview,
  RemoteView,
  RepoChoice,
  SignInCode,
} from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";

const scenario = new URLSearchParams(location.search).get("git") ?? "connected";
const LOGIN = "hatem-lab";
const NETWORK_MS = 900;
const now = Date.now() / 1000;

const github = (slug: string): RemoteView => ({ url: `git@github.com:${slug}.git`, slug, webUrl: `https://github.com/${slug}` });
/** The same wording the Rust side picks (commands/git/changes.rs). */
function discardPrompt(path: string, kind: ChangeRow["kind"], original: string | null): DiscardPrompt {
  if (kind === "untracked")
    return { title: "Delete this new file?", detail: `${path} has never been committed, so it will be gone for good.`, confirm: "Delete file" };
  if (kind === "added")
    return {
      title: "Delete this new file?",
      detail: `${path} is staged but has never been committed. Discarding deletes it from the disk for good.`,
      confirm: "Delete file",
    };
  if (original)
    return {
      title: "Undo this rename?",
      detail: `${path} goes back to being ${original}, as in the last commit. Changes made to it since then will be lost.`,
      confirm: "Undo rename",
    };
  return { title: "Throw away these changes?", detail: `Your changes to ${path} since the last commit will be lost. This cannot be undone.`, confirm: "Discard changes" };
}

const change = (path: string, kind: ChangeRow["kind"], staged = false, original: string | null = null): ChangeRow => {
  const at = path.lastIndexOf("/");
  const discard = discardPrompt(path, kind, original);
  return { path, file: path.slice(at + 1), folder: at < 0 ? "" : path.slice(0, at), kind, staged, partlyStaged: false, original, discard };
};

const RECORDS = [
  change(".rlab/cards/r0010-smoke-run-and-vram-time.md", "modified"),
  change(".rlab/traces/r0010/check-1.json", "untracked"),
  change("research/decision-log.md", "modified"),
];

let isRepo = scenario !== "not-a-repo";
let remote: RemoteView | null = scenario === "unpublished" || scenario === "not-a-repo" ? null : github(`${LOGIN}/lpl-convnet`);
let upstream: string | null = remote ? "origin/main" : null;
let ahead = remote ? 2 : 0;
let behind = remote ? 1 : 0;
let autoCommit = true;
let autoPush = false;
let busy: Busy | null = null;
function startingChanges(): ChangeRow[] {
  if (scenario === "clean" || scenario === "not-a-repo") return [];
  if (scenario === "records-only") return [...RECORDS];
  if (scenario === "staged-new") return [change("notes/plan.md", "added", true), change("src/probe.py", "renamed", true, "src/eval_probe.py")];
  return [
    change("src/model/lpl_layer.py", "modified"),
    change("src/train.py", "modified", true),
    change("configs/stl10_probe.yaml", "untracked"),
    change("data/splits/old_split.csv", "deleted"),
    change("notebooks/layer_probe.ipynb", "untracked"),
    ...RECORDS,
  ];
}
let changes: ChangeRow[] = startingChanges();
let recent: CommitRow[] = [
  { hash: "9c41e07", subject: "Add the LPL ConvNet with the decorrelation term", author: "Hatem Saadallah", time: now - 3 * 3600 },
  { hash: "51ab2d3", subject: "STL-10 data pipeline with the paper's augmentations", author: "rlab", time: now - 26 * 3600 },
  { hash: "0e7f6c1", subject: "Record the reproduction plan", author: "Hatem Saadallah", time: now - 4 * 86400 },
  { hash: "a83d915", subject: "Start the project", author: "Hatem Saadallah", time: now - 9 * 86400 },
];
let account: AccountStatus =
  scenario === "signed-out" || scenario === "unpublished" ? { kind: "signed-out" } : scenario === "no-cli" ? { kind: "no-cli" } : { kind: "signed-in", login: LOGIN };
let signIn: SignInCode | null = null;
let notice: AccountNotice | null = null;

/** What the plugins were asked to do, for the tests to read. */
const calls = { opened: [] as string[], copied: [] as string[], failOverview: false };
Object.assign(window, { __gitMock: calls });

const isRecord = (path: string) => path.startsWith(".rlab/") || path === "research/decision-log.md";
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

function scope(): CommitScope {
  const staged = changes.filter((row) => row.staged).length;
  if (staged > 0) return { kind: "staged", files: staged };
  const records = changes.filter((row) => isRecord(row.path)).length;
  const work = changes.length - records;
  if (work === 0) return records > 0 ? { kind: "only-records", records } : { kind: "nothing" };
  return { kind: "everything", work, records, tooLarge: 0 };
}

function commitNote(): string | null {
  const kind = scope().kind;
  if (kind !== "only-records") return null;
  return autoCommit ? "Only Assay's records changed; Assay commits them as substeps finish." : "Only Assay's records changed. Stage them below to commit them yourself.";
}

function syncNote(): string | null {
  if (!upstream) return "The branch main is not on the remote yet. Publish it to push your commits.";
  if (ahead && behind) return `${ahead} commits here and ${behind} commit on the remote are not in both places. Sync pulls, then pushes.`;
  if (ahead) return `${ahead} commits on this computer are not on the remote yet. Sync pushes them.`;
  if (behind) return `${behind} commit on the remote is not here yet. Sync pulls it.`;
  return null;
}

let revision = 0;

function overview(): GitOverview {
  if (calls.failOverview) throw "git status: fatal: not a git repository (or any of the parent directories): .git";
  if (!isRepo) return { isRepo: false, busy, repo: null };
  return {
    isRepo: true,
    busy,
    repo: {
      branch: "main",
      upstream,
      ahead,
      behind,
      remote,
      syncNote: syncNote(),
      work: changes.filter((row) => !isRecord(row.path)),
      records: changes.filter((row) => isRecord(row.path)),
      commit: scope(),
      commitNote: commitNote(),
      recent,
      hasCommits: recent.length > 0,
      inside: null,
      revision: String(revision),
      autoCommit,
      autoPush,
      suggestedName: "neuroscience-project",
    },
  };
}

const LABELS: Partial<Record<GitAction, string>> = {
  sync: "Syncing with the remote…",
  pull: "Pulling from the remote…",
  push: "Pushing to the remote…",
  fetch: "Fetching from the remote…",
  publish: "Publishing to GitHub…",
  "commit-and-sync": "Committing and syncing…",
  "sign-out": "Signing out of GitHub…",
};

/** Like the Rust side: one action at a time, announced while it runs. */
async function network<T>(action: GitAction, work: () => T): Promise<T> {
  if (busy) throw `Wait a moment: Assay is still ${busy.label.replace("…", "").toLowerCase()}.`;
  busy = { action, label: LABELS[action] ?? "Working…" };
  changed();
  await wait(NETWORK_MS);
  try {
    return work();
  } finally {
    busy = null;
    changed();
  }
}

function done<T>(value: T): T {
  revision += 1;
  changed();
  return value;
}

function commit(message: string): string {
  if (!message.trim()) throw "Write a commit message first.";
  if (changes.length === 0) throw "There is nothing to commit.";
  const staged = changes.some((row) => row.staged);
  if (!staged && changes.every((row) => isRecord(row.path))) throw "Only Assay's records changed; Assay commits them as substeps finish.";
  // Like the Rust side, the commit's decision-log entry is left as a change of its own.
  changes = staged ? changes.filter((row) => !row.staged) : [change("research/decision-log.md", "modified")];
  const hash = "e41c2a9";
  recent = [{ hash, subject: message.trim().split("\n")[0] ?? "", author: "Hatem Saadallah", time: Date.now() / 1000 }, ...recent].slice(0, 8);
  ahead += 1;
  return hash;
}

function setRemote(url: string) {
  const trimmed = url.trim();
  if (!trimmed || /\s/.test(trimmed)) throw "Enter a repository URL, e.g. git@github.com:you/project.git";
  const slug = trimmed.match(/github\.com[:/](.+?)(\.git)?$/)?.[1];
  remote = slug ? github(slug) : { url: trimmed, slug: null, webUrl: null };
  remote.url = trimmed;
}

function diffLines(path: string): DiffLine[] {
  const line = (kind: DiffLine["kind"], text: string, oldLine: number | null, newLine: number | null): DiffLine => ({ kind, text, oldLine, newLine });
  if (path.endsWith(".py")) {
    return [
      line("hunk", "@@ -41,9 +41,14 @@ class LPLLayer(nn.Module):", null, null),
      line("context", "    def forward(self, x: torch.Tensor) -> torch.Tensor:", 41, 41),
      line("context", "        z = self.conv(x)", 42, 42),
      line("removed", "        loss = self.hebbian(z) + self.predictive(z)", 43, null),
      line("added", "        hebbian = self.hebbian(z)", null, 43),
      line("added", "        predictive = self.predictive(z)", null, 44),
      line("added", "        decorrelation = self.decorrelation(z, eps=1e-4)", null, 45),
      line("added", "        loss = hebbian + predictive + self.lambda_decorr * decorrelation", null, 46),
      line("context", "        self.local_loss = loss", 44, 47),
      line("context", "        return z.detach()", 45, 48),
      line("hunk", "@@ -88,3 +91,5 @@ def build(config: dict) -> nn.Sequential:", null, null),
      line("removed", "    return nn.Sequential(*layers)", 88, null),
      line("added", "    model = nn.Sequential(*layers)", null, 91),
      line("added", "    model.lambda_decorr = config.get(\"lambda_decorr\", 10.0)", null, 92),
      line("added", "    return model", null, 93),
    ];
  }
  if (path.endsWith(".csv")) return [line("hunk", "@@ -1,3 +0,0 @@", null, null), line("removed", "split,index", 1, null), line("removed", "train,0", 2, null), line("removed", "train,1", 3, null)];
  return [line("added", "dataset: stl10", null, 1), line("added", "probe_layers: [1, 2, 3, 4]", null, 2), line("added", "epochs: 40", null, 3)];
}

function diff(path: string): DiffView {
  const row = changes.find((item) => item.path === path);
  if (!row) throw `${path} has no changes any more.`;
  if (path.endsWith(".ipynb")) return { path, lines: [], added: 0, removed: 0, cut: 0, notice: { kind: "too-large", bytes: 2_412_000 } };
  const lines = diffLines(path);
  const count = (kind: DiffLine["kind"]) => lines.filter((item) => item.kind === kind).length;
  return { path, lines, added: count("added"), removed: count("removed"), cut: 0, notice: null };
}

const repos: RepoChoice[] = [
  { nameWithOwner: `${LOGIN}/lpl-convnet`, isPrivate: true, remoteUrl: `https://github.com/${LOGIN}/lpl-convnet.git` },
  { nameWithOwner: `${LOGIN}/stl10-probes`, isPrivate: false, remoteUrl: `https://github.com/${LOGIN}/stl10-probes.git` },
  { nameWithOwner: `${LOGIN}/thesis-notes`, isPrivate: true, remoteUrl: `https://github.com/${LOGIN}/thesis-notes.git` },
];

function finishSignIn() {
  if (!signIn) return;
  signIn = null;
  account = { kind: "signed-in", login: LOGIN };
  notice = { text: `Signed in to GitHub as ${LOGIN}.`, ok: true };
  changed();
}

const paths = (args: Record<string, unknown>) => args.paths as string[];
const setStaged = (list: string[], staged: boolean) => {
  changes = changes.map((row) => (list.includes(row.path) ? { ...row, staged } : row));
};

export const handlers: Record<string, Handler> = {
  git_overview: () => overview(),
  git_diff: ({ path }) => diff(path as string),
  git_init: () => {
    isRepo = true;
    changes = [change("README.md", "untracked"), change("src/train.py", "untracked")];
    recent = [];
    return done("Started a git repository. Your files are not committed yet.");
  },
  git_stage: (args) => {
    setStaged(paths(args), true);
    return done(null);
  },
  git_unstage: (args) => {
    setStaged(paths(args), false);
    return done(null);
  },
  git_discard: ({ path }) => {
    const row = changes.find((item) => item.path === path);
    changes = changes.filter((item) => item.path !== path);
    if (row?.kind === "untracked" || row?.kind === "added") return done(`Deleted ${path as string}.`);
    if (row?.original) return done(`Undid the rename: ${row.original} is back.`);
    return done(`Threw away the changes to ${path as string}.`);
  },
  git_commit: ({ message, sync }) => {
    if (!sync) return done(`Committed ${commit(message as string)}.`);
    const hash = commit(message as string);
    return network("commit-and-sync", () => {
      ahead = 0;
      behind = 0;
      return `Committed ${hash} and synced with the remote.`;
    });
  },
  git_ask_lead_to_commit: () => "Asked the lead to write the commit; follow it in the project chat.",
  git_sync: () =>
    network("sync", () => {
      const published = upstream !== null;
      upstream = "origin/main";
      ahead = 0;
      behind = 0;
      return published ? "Synced with the remote." : "Published the branch. Sync from now on keeps it up to date.";
    }),
  git_pull: () => network("pull", () => ((behind = 0), "Pulled 1 commit.")),
  git_push: () => network("push", () => ((ahead = 0), "Pushed to the remote.")),
  git_fetch: () => network("fetch", () => "Fetched. 1 commit on the remote is not here yet; Sync pulls it."),
  git_change_remote: ({ url }) => {
    setRemote(url as string);
    return done("Remote saved.");
  },
  git_connect: ({ url }) => {
    setRemote(url as string);
    upstream = null;
    return done(`Connected to ${(url as string).trim()}. Sync to push your commits.`);
  },
  git_remove_remote: () => {
    remote = null;
    upstream = null;
    ahead = 0;
    behind = 0;
    return done("Removed the remote. Your commits are still here.");
  },
  git_repositories: async () => {
    await wait(400);
    return repos;
  },
  git_check_repo_name: ({ name }) => {
    const trimmed = (name as string).trim();
    if (!trimmed) return "Give the repository a name.";
    if (trimmed.includes(" ")) return "Use letters, digits, “-”, “_” or “.” only; spaces cannot be in a repository name.";
    return null;
  },
  git_publish: ({ name }) =>
    network("publish", () => {
      if (recent.length === 0) throw "Commit your files first: publishing pushes the branch, and it has no commits yet.";
      remote = github(`${LOGIN}/${name as string}`);
      upstream = "origin/main";
      ahead = 0;
      return `Published to https://github.com/${LOGIN}/${name as string}`;
    }),
  git_save_automation: ({ autoCommit: commitOn, autoPush: pushOn }) => {
    autoCommit = commitOn as boolean;
    autoPush = pushOn as boolean;
    return done("Git settings saved.");
  },
  git_account: () => ({ status: account, starting: false, signIn, notice }),
  git_start_sign_in: () => {
    notice = null;
    signIn = { code: "B4F2-91KD", deviceUrl: "https://github.com/login/device" };
    setTimeout(finishSignIn, 2500);
    return done(signIn);
  },
  git_cancel_sign_in: () => {
    signIn = null;
    notice = { text: "Sign-in cancelled.", ok: true };
    return done(null);
  },
  git_sign_out: ({ login }) =>
    network("sign-out", () => {
      account = { kind: "signed-out" };
      return `Signed out of GitHub (${login as string}).`;
    }),
  "plugin:opener|open_url": ({ url }) => {
    calls.opened.push(url as string);
    return null;
  },
  "plugin:clipboard-manager|write_text": ({ text }) => {
    calls.copied.push(text as string);
    return null;
  },
};
