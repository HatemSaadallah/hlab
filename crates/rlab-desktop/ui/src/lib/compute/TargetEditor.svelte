<script lang="ts">
  // Adding or editing a Slurm cluster or SSH server: where it is, its job defaults, the VPN
  // it needs, and which file it is saved in. Enter saves; Escape cancels.
  import { CircleCheck, KeyRound, PlugZap } from "@lucide/svelte";
  import { commands, type FormKind, type Scope, type TargetForm, type VpnChoice } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import { connection, slurm, type TextField } from "./fields";
  import Segmented from "./Segmented.svelte";

  type Props = {
    form: TargetForm;
    personalFile: string | null;
    projectFile: string;
    onsaved: (key: string, message: string) => void;
    oncancel: () => void;
  };
  let { form = $bindable(), personalFile, projectFile, onsaved, oncancel }: Props = $props();

  let saving = $state(false);
  let problem = $state<string | null>(null);
  let test = $state<{ running: boolean; text: string; ok: boolean } | null>(null);

  const kinds: { value: FormKind; label: string; hint: string }[] = [
    { value: "slurm", label: "Slurm cluster", hint: "Jobs go through sbatch" },
    { value: "ssh", label: "SSH server", hint: "Runs start directly over ssh" },
  ];
  const vpns: { value: VpnChoice; label: string }[] = [
    { value: "none", label: "No VPN" },
    { value: "global-protect", label: "GlobalProtect" },
    { value: "network-manager", label: "NetworkManager" },
    { value: "interface", label: "Other (tunnel interface)" },
  ];
  const scopes = $derived<{ value: Scope; label: string; hint: string }[]>([
    { value: "everywhere", label: "All my projects", hint: personalFile ?? "needs HOME or XDG_CONFIG_HOME" },
    { value: "project", label: "This project only", hint: `${projectFile}, committed with the project` },
  ]);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    problem = null;
    const result = await commands.computeSaveTarget(form);
    saving = false;
    if (result.status === "ok") onsaved(result.data.key, result.data.message);
    else problem = result.error;
  }

  async function testConnection() {
    test = { running: true, text: `Connecting to ${form.host.trim() || "…"}`, ok: true };
    const result = await commands.computeTestConnection(form);
    test = result.status === "ok" ? { running: false, text: result.data, ok: true } : { running: false, text: result.error, ok: false };
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      oncancel();
    }
  }

  function focusFirst(node: HTMLInputElement) {
    node.focus();
  }
</script>

{#snippet field(spec: TextField, first = false)}
  <label class="flex flex-col gap-1 {spec.wide ? '@2xl:col-span-2' : ''}">
    <span class="text-[12px] font-medium text-muted">{spec.label}</span>
    {#if first}
      <input use:focusFirst bind:value={form[spec.key]} placeholder={spec.placeholder} autocomplete="off" spellcheck="false" class="h-8.5 rounded-lg border border-line bg-surface-2 px-2.5 text-[13px] outline-none placeholder:text-faint focus:border-accent/60 {spec.mono ? 'font-mono text-[12.5px]' : ''}" />
    {:else}
      <input bind:value={form[spec.key]} placeholder={spec.placeholder} autocomplete="off" spellcheck="false" class="h-8.5 rounded-lg border border-line bg-surface-2 px-2.5 text-[13px] outline-none placeholder:text-faint focus:border-accent/60 {spec.mono ? 'font-mono text-[12.5px]' : ''}" />
    {/if}
    {#if spec.hint}<span class="text-[11.5px] text-faint">{spec.hint}</span>{/if}
  </label>
{/snippet}

{#snippet section(title: string, detail: string)}
  <div class="col-span-full mt-2 border-t border-line pt-4">
    <h3 class="text-[13px] font-semibold">{title}</h3>
    <p class="text-[12px] text-muted">{detail}</p>
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form class="rounded-panel border border-line bg-surface p-5 shadow-panel" onsubmit={save} oninput={() => (problem = null)} {onkeydown} aria-label={form.editing ? `Edit ${form.editing}` : "Add compute"}>
  <header class="mb-4">
    <h2 class="text-[17px] font-semibold tracking-tight">{form.editing ? `Edit ${form.editing}` : "Add compute"}</h2>
    <p class="text-[12.5px] text-muted">A machine rlab reaches with your SSH key, to run experiments on.</p>
  </header>

  <div class="grid grid-cols-1 gap-x-4 gap-y-3 @2xl:grid-cols-2">
    <div class="col-span-full"><Segmented bind:value={form.kind} choices={kinds} label="Kind" /></div>

    {@render section("Connection", "How to reach it and where rlab works there.")}
    {#each connection as spec, index (spec.key)}{@render field(spec, index === 0 && !form.editing)}{/each}

    {#if form.kind === "slurm"}
      {@render section("Job defaults", "What each job asks Slurm for; leave a field empty to use the cluster's default.")}
      <div class="col-span-full grid grid-cols-2 gap-x-4 gap-y-3 @2xl:grid-cols-3">
        {#each slurm as spec (spec.key)}{@render field(spec)}{/each}
      </div>
    {/if}

    {@render section("VPN", "The VPN this connection needs. rlab checks it before every ssh call, and never stores VPN passwords.")}
    <div class="col-span-full"><Segmented bind:value={form.vpn} choices={vpns} label="VPN" /></div>
    {#if form.vpn === "global-protect"}
      {@render field({ key: "vpnPortal", label: "Portal", placeholder: "vpnstudents.unibocconi.it", mono: true })}
    {:else if form.vpn === "network-manager"}
      {@render field({ key: "vpnConnection", label: "NetworkManager connection", placeholder: "University VPN" })}
    {/if}
    {#if form.vpn !== "none"}
      {@render field({ key: "vpnInterface", label: form.vpn === "interface" ? "Tunnel interface" : "Tunnel interface (optional)", placeholder: "gpd0, tun0 or wg0", mono: true, hint: "Counts as connected while this interface is up." })}
    {/if}

    {@render section("Save for", "Personal targets stay on this computer; project targets travel with the project.")}
    <div class="col-span-full"><Segmented bind:value={form.scope} choices={scopes} label="Save for" /></div>
  </div>

  <p class="mt-5 flex items-center gap-1.5 text-[11.5px] text-faint">
    <KeyRound size={12} /> rlab connects with your SSH key through the system ssh; it never stores passwords or keys.
  </p>

  {#if problem}
    <p role="alert" class="mt-3 rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{problem}</p>
  {/if}

  {#if test}
    <p
      aria-live="polite"
      class="mt-3 flex items-center gap-1.5 rounded-md px-3 py-2 text-[12px] {test.running
        ? 'bg-surface-2 text-muted'
        : test.ok
          ? 'bg-success/10 text-success'
          : 'bg-danger/10 text-danger'}"
    >
      {#if test.ok && !test.running}<CircleCheck size={13} class="shrink-0" />{/if}
      <span class="selectable min-w-0 break-words">{test.text}</span>
    </p>
  {/if}

  <footer class="mt-4 flex flex-wrap items-center gap-2 border-t border-line pt-4">
    <Button size="sm" busy={test?.running} onclick={testConnection}><PlugZap size={13} /> Test connection</Button>
    <span class="flex-1"></span>
    <Button size="sm" variant="ghost" onclick={oncancel}>Cancel</Button>
    <Button size="sm" variant="primary" type="submit" busy={saving}>Save</Button>
  </footer>
</form>
