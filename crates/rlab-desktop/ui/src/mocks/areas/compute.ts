// Fake Compute commands. They follow the Rust rules that matter on screen: a closed VPN
// stops a read before ssh, reads take a moment and keep the last reading meanwhile, the
// accounts on one cluster are read together, and the form is checked before saving.
// `?compute=empty` starts with no targets; `?compute=slow` makes reads take 30 s.
import type {
  ComputeOverview,
  Detail,
  ListItem,
  ReadInfo,
  ReadState,
  TargetDetail,
  TargetForm,
  Tone,
  VpnView,
} from "$lib/ipc/bindings";
import { changed } from "../changed";
import type { Handler } from "../install";
import { cancelledJobs, hfRules } from "./compute/hf";
import { cluster, folders, hfCompute, huggingFace, kaggle, local, tail, targets, type FakeTarget } from "./compute/data";

type Read = { state: ReadState; at: number | null; data: unknown; error: string | null };
type VpnState = "not-checked" | "checking" | "connecting" | "connected" | "disconnected";

const params = new URLSearchParams(location.search);
const delay = params.get("compute") === "slow" ? 30_000 : 400;
const all: FakeTarget[] = params.get("compute") === "empty" ? [] : targets();
const reads = new Map<string, Read>();
const vpn: { hpc: VpnState; up: boolean } = { hpc: "not-checked", up: false };
let selected: string | null = null;
let opened = false;

/** What the page asked the clipboard and the browser to do, for the tests. */
export const outside = { copied: [] as string[], opened: [] as string[] };
(window as unknown as { computeOutside: typeof outside }).computeOutside = outside;

/** What happens outside Assay, for the tests: the researcher connects the VPN in its own app. */
(window as unknown as { computeWorld: { connectVpnElsewhere: () => void } }).computeWorld = {
  connectVpnElsewhere: () => (vpn.up = true),
};

const now = () => Date.now() / 1000;
const key = (name: string) => `target:${name}`;
const find = (name: string) => all.find((target) => target.name === name);

function info(read: Read | undefined): ReadInfo {
  return { state: read?.state ?? "not-read", checkedAt: read?.at ?? null, error: read?.error ?? null };
}

function later(work: () => void) {
  setTimeout(() => {
    work();
    changed();
  }, delay);
}

function readTarget(target: FakeTarget) {
  const id = key(target.name);
  const last = reads.get(id);
  if (last?.state === "reading") return;
  reads.set(id, { state: "reading", at: last?.at ?? null, data: last?.data ?? null, error: null });
  if (target.form.vpn !== "none") vpn.hpc = "checking";
  later(() => {
    if (target.form.vpn !== "none") vpn.hpc = vpn.up ? "connected" : "disconnected";
    if (target.form.vpn !== "none" && !vpn.up) {
      reads.set(id, { state: "needs-vpn", at: now(), data: null, error: null });
      return;
    }
    const read = target.read;
    if (typeof read === "string") reads.set(id, { state: "failed", at: now(), data: null, error: read });
    else reads.set(id, { state: "ready", at: now(), data: read, error: null });
  });
}

function readFixed(id: string, data: unknown) {
  const last = reads.get(id);
  reads.set(id, { state: "reading", at: last?.at ?? null, data: last?.data ?? null, error: null });
  later(() => reads.set(id, { state: "ready", at: now(), data, error: null }));
}

function vpnView(): VpnView {
  const command = "globalprotect connect --portal vpn.example.edu";
  const views: Record<VpnState, Omit<VpnView, "client" | "connectCommand" | "checkedAt">> = {
    "not-checked": { status: "not-checked", headline: "GlobalProtect VPN not checked yet", detail: null, canConnect: true },
    checking: { status: "checking", headline: "Checking the VPN…", detail: null, canConnect: false },
    connecting: { status: "connecting", headline: "Connecting hpc's VPN…", detail: "GlobalProtect may ask you to sign in.", canConnect: false },
    connected: { status: "connected", headline: "VPN connected", detail: "GlobalProtect · vpn.example.edu", canConnect: false },
    disconnected: {
      status: "disconnected",
      headline: "Needs its GlobalProtect VPN, which is not connected",
      detail: "Assay waits for the VPN instead of letting ssh to hpc time out. Connect it here, or copy the command into a terminal.",
      canConnect: true,
    },
  };
  return { client: "GlobalProtect", connectCommand: command, checkedAt: now() - 90, ...views[vpn.hpc] };
}

function status(target: FakeTarget): { status: string; tone: Tone } {
  if (target.form.vpn !== "none" && vpn.hpc === "disconnected") return { status: "Connect the VPN", tone: "warn" };
  if (target.form.vpn !== "none" && vpn.hpc === "connecting") return { status: "Connecting the VPN…", tone: "busy" };
  const read = reads.get(key(target.name));
  if (!read) return { status: "Not read yet", tone: "neutral" };
  if (read.state === "reading") return { status: "Reading…", tone: "busy" };
  if (read.state === "failed") return { status: "Could not connect", tone: "bad" };
  if (read.state === "needs-vpn") return { status: "Connect the VPN", tone: "warn" };
  if (typeof target.read === "object" && "hostname" in target.read) return { status: `Reachable · ${target.read.hostname}`, tone: "good" };
  const jobs = (read.data as ReturnType<typeof cluster>).jobs.filter((job) => job.state === "running").length;
  return { status: `5 GPUs free · ${jobs === 0 ? "no jobs of yours running" : `${jobs} of your jobs running`}`, tone: "good" };
}

function item(target: FakeTarget): ListItem {
  const machine = target.form.host.split("@").pop() ?? "";
  const parts = [target.form.kind === "slurm" ? "Slurm cluster" : "SSH server", machine, target.form.partition, target.form.vpn !== "none" ? "GlobalProtect VPN" : ""];
  return {
    key: key(target.name),
    kind: target.form.kind,
    title: target.form.label ? `${target.form.label} · ${target.name}` : target.name,
    subtitle: parts.filter(Boolean).join(" · "),
    ...status(target),
  };
}

function fixedStatus(id: string, good: string): { status: string; tone: Tone } {
  const read = reads.get(id);
  if (!read) return { status: "Not read yet", tone: "neutral" };
  if (read.state === "reading") return { status: "Reading…", tone: "busy" };
  return { status: good, tone: "good" };
}

function siblings(name: string) {
  const machine = (target: FakeTarget) => target.form.host.split("@").pop();
  const mine = find(name);
  if (!mine || mine.form.kind !== "slurm") return [];
  return all
    .filter((other) => other.name !== name && other.form.kind === "slurm" && machine(other) === machine(mine))
    .map((other) => {
      const read = reads.get(key(other.name));
      const summary = read?.state === "ready" ? (other.name === "hpc" ? "1 of 2 GPUs, 1 job" : "0 of 2 GPUs, 0 jobs") : read?.state === "needs-vpn" ? "needs its VPN" : read?.state === "reading" ? "reading…" : "open to read";
      return { key: key(other.name), label: other.form.label || other.name, state: read?.state ?? "not-read", summary };
    });
}

function targetDetail(target: FakeTarget): TargetDetail {
  const read = reads.get(key(target.name));
  const data = read?.data;
  return {
    key: key(target.name),
    name: target.name,
    title: item(target).title,
    kind: target.form.kind,
    kindLabel: target.form.kind === "slurm" ? "Slurm cluster" : "SSH server",
    host: target.form.host,
    workdir: target.form.workdir || "~",
    scope: target.form.scope,
    scopeLabel: target.form.scope === "project" ? "This project only" : "All my projects",
    read: info(read),
    vpn: target.form.vpn !== "none" ? vpnView() : null,
    cluster: data && typeof data === "object" && "capacity" in data ? (data as ReturnType<typeof cluster>) : null,
    hostname: data && typeof data === "object" && "hostname" in data ? (data as { hostname: string }).hostname : null,
    siblings: siblings(target.name),
    sshCommand: `ssh ${target.form.host}`,
  };
}

function current(): string {
  if (selected && (selected.startsWith("target:") ? find(selected.slice(7)) : true)) return selected;
  return all[0] ? key(all[0].name) : "local";
}

function detail(id: string): Detail {
  const empty: Detail = { target: null, local: null, kaggle: null, huggingFace: null };
  if (id.startsWith("target:")) return { ...empty, target: targetDetail(find(id.slice(7))!) };
  const read = reads.get(id);
  if (id === "local") return { ...empty, local: { read: info(read), data: read?.data as typeof local } };
  if (id === "kaggle") return { ...empty, kaggle: { read: info(read), data: read?.data as typeof kaggle } };
  const account = (read?.data as typeof huggingFace) ?? null;
  return { ...empty, huggingFace: { read: info(read), account, compute: account ? hfCompute() : null, computeError: null } };
}

function overview(): ComputeOverview {
  const items: ListItem[] = all.map(item);
  items.push({ key: "local", kind: "local", title: "This computer", subtitle: "GPUs, memory and disk here", ...fixedStatus("local", "22.0 GB disk free") });
  items.push({ key: "kaggle", kind: "kaggle", title: "Kaggle", subtitle: "Notebooks and datasets", ...fixedStatus("kaggle", "Connected") });
  items.push({ key: "hugging-face", kind: "hugging-face", title: "Hugging Face", subtitle: "Hub account and repositories", ...fixedStatus("hugging-face", "Connected") });
  const id = current();
  return { error: null, items, selected: id, detail: detail(id), personalFile: "~/.config/rlab/targets.toml", projectFile: "research/targets.toml" };
}

function open(id: string) {
  if (id.startsWith("target:")) {
    const target = find(id.slice(7));
    if (!target) return;
    for (const name of [target.name, ...siblings(target.name).map((sibling) => sibling.key.slice(7))]) {
      if (!reads.has(key(name))) readTarget(find(name)!);
    }
  } else if (id === "kaggle" && !reads.has(id)) readFixed(id, kaggle);
  else if (id === "hugging-face" && !reads.has(id)) readFixed(id, huggingFace);
  if (!reads.has("local")) readFixed("local", local);
}

function refresh(id: string) {
  if (id.startsWith("target:")) readTarget(find(id.slice(7))!);
  else readFixed(id, { local, kaggle, "hugging-face": huggingFace }[id]);
}

function check(form: TargetForm): string | null {
  if (!form.name.trim()) return "Give the target a short name, e.g. hpc.";
  if (!/^[A-Za-z0-9_-]+$/.test(form.name.trim())) return "A name can only use letters, digits, - and _.";
  if (form.editing !== form.name && find(form.name)) return `There is already a target named ${form.name}.`;
  if (!form.host.trim()) return "Enter the SSH login, e.g. you@cluster.university.edu.";
  if (form.kind === "slurm" && form.cpus.trim() && !/^\d+$/.test(form.cpus.trim())) return "CPUs must be a whole number.";
  if (form.vpn === "global-protect" && !form.vpnPortal.trim()) return "Enter the GlobalProtect portal, e.g. vpn.university.edu.";
  return null;
}

const blank: TargetForm = { editing: null, kind: "slurm", name: "", label: "", host: "", workdir: "", envSetup: "", partition: "", qos: "", gres: "", time: "", mem: "", cpus: "", vpn: "none", vpnPortal: "", vpnConnection: "", vpnInterface: "", scope: "everywhere" };

function fail(message: string): never {
  throw message;
}

/** Runs going right now, as the run monitor would report them. */
function running() {
  const now = Math.floor(Date.now() / 1000);
  const run = (cardId: string, cardTitle: string, id: string, minutes: number, jobId: string | null, waiting = false) => ({
    cardId,
    cardTitle,
    run: id,
    kindLabel: "Full run",
    startedUnix: now - minutes * 60,
    jobId,
    waiting,
  });
  const hpc = [
    run("r0012-conv-net-with-full-lpl", "Conv net with full LPL", "r2", 192, "797405"),
    run("r0013-conv-net-ablations", "Conv net ablations", "r1", 48, "797433"),
    run("r0014-conv-net-baselines", "Conv net baselines", "r1", 12, "797460", true),
  ];
  const local = [run("r0011-toy-runs-lpl-hebbian-only", "Toy runs: LPL, Hebbian-only, predictive-only", "r5", 6, null)];
  return {
    running: 3,
    waiting: 1,
    items: [
      { key: "local", running: 1, waiting: 0, runs: local },
      { key: "target:hpc", running: 2, waiting: 1, runs: hpc },
    ],
  };
}

export const handlers: Record<string, Handler> = {
  hf_save_rules: ({ defaultFlavor, askAboveUsd, stopAtUsd }) => {
    if ((stopAtUsd as number) < (askAboveUsd as number)) throw "Stopping a run must come at or above the amount Assay asks about.";
    hfRules.defaultFlavor = defaultFlavor as string;
    hfRules.askAboveUsd = askAboveUsd as number;
    hfRules.stopAtUsd = stopAtUsd as number;
    changed();
    return null;
  },
  hf_cancel_job: ({ jobId }) => {
    cancelledJobs.add(jobId as string);
    changed();
    return null;
  },
  compute_running: () => running(),
  compute_overview: () => {
    // As in Rust: once the tab has opened, whatever shows gets read, e.g. the first item
    // after a remove.
    if (opened) open(current());
    return overview();
  },
  compute_select: ({ key: id }) => {
    opened = true;
    if (typeof id === "string") selected = id;
    open(current());
    changed();
    return null;
  },
  compute_refresh: ({ key: id }) => {
    refresh(id as string);
    changed();
    return null;
  },
  compute_check_vpn: () => {
    vpn.hpc = "checking";
    changed();
    later(() => {
      vpn.hpc = vpn.up ? "connected" : "disconnected";
      // A VPN found up reads the target that waited for it.
      if (vpn.up && reads.get(key("hpc"))?.state === "needs-vpn") readTarget(find("hpc")!);
    });
    return null;
  },
  compute_connect_vpn: async () => {
    vpn.hpc = "connecting";
    changed();
    await new Promise((done) => setTimeout(done, delay));
    vpn.up = true;
    vpn.hpc = "connected";
    readTarget(find("hpc")!);
    changed();
    return "VPN connected. Reading hpc now.";
  },
  compute_target_form: ({ name }) => (name ? structuredClone(find(name as string)!.form) : structuredClone(blank)),
  compute_save_target: ({ form }) => {
    const filled = form as TargetForm;
    const problem = check(filled);
    if (problem) fail(problem);
    const existing = filled.editing ? find(filled.editing) : undefined;
    const saved = { ...filled, editing: filled.name };
    if (existing) Object.assign(existing, { name: filled.name, form: saved });
    else all.push({ name: filled.name, form: saved, read: filled.kind === "slurm" ? cluster(0) : { hostname: filled.name } });
    all.sort((a, b) => a.name.localeCompare(b.name));
    selected = key(filled.name);
    reads.delete(selected);
    open(selected);
    changed();
    const place = filled.scope === "project" ? "this project only" : "all my projects";
    return { message: `Saved ${filled.name} for ${place}.`, key: selected };
  },
  compute_remove_target: ({ name }) => {
    all.splice(all.findIndex((target) => target.name === name), 1);
    selected = null;
    changed();
    return `Removed ${name}. Runs that used it keep their records.`;
  },
  compute_test_connection: async ({ form }) => {
    const filled = form as TargetForm;
    if (!filled.host.trim()) fail("Enter the SSH login first.");
    await new Promise((done) => setTimeout(done, delay));
    return `Connected: ${filled.host.split("@").pop()?.split(".")[0]}`;
  },
  compute_cancel_job: ({ name, jobId }) => {
    const target = find(name as string)!;
    target.read = cluster(0);
    readTarget(target);
    changed();
    return `Cancelled job ${jobId}.`;
  },
  compute_list_files: async ({ path }) => {
    await new Promise((done) => setTimeout(done, 200));
    const entries = folders[(path as string[]).join("/")];
    return entries ?? fail("ls: cannot open directory: Permission denied");
  },
  compute_tail_file: async ({ path }) => {
    await new Promise((done) => setTimeout(done, 200));
    const parts = path as string[];
    return { name: parts[parts.length - 1], text: tail, lines: 40 };
  },
  "plugin:clipboard-manager|write_text": ({ text }) => {
    outside.copied.push(text as string);
    return null;
  },
  "plugin:opener|open_url": ({ url }) => {
    outside.opened.push(url as string);
    return null;
  },
};
