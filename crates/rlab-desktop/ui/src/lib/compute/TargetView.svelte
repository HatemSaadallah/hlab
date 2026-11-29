<script lang="ts">
  // One cluster account or SSH server: its VPN, what it can do now, its jobs and files.
  import { Boxes, CircleCheck, Pencil, Server, Trash2 } from "@lucide/svelte";
  import { commands, type TargetDetail } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import Capacity from "./Capacity.svelte";
  import Confirm from "./Confirm.svelte";
  import DetailHeader from "./DetailHeader.svelte";
  import FileBrowser from "./FileBrowser.svelte";
  import Jobs from "./Jobs.svelte";
  import Limits from "./Limits.svelte";
  import Nodes from "./Nodes.svelte";
  import ReadProblem from "./ReadProblem.svelte";
  import Storage from "./Storage.svelte";
  import { useTab } from "./tab";
  import VpnStrip from "./VpnStrip.svelte";

  let { target }: { target: TargetDetail } = $props();
  const tab = useTab();
  let removing = $state(false);

  const reading = $derived(target.read.state === "reading");
  const blocked = $derived(target.read.state === "needs-vpn");

  async function remove() {
    removing = false;
    await tab.run(() => commands.computeRemoveTarget(target.name));
  }
</script>

<DetailHeader
  icon={target.kind === "slurm" ? Boxes : Server}
  title={target.title}
  badge={target.kindLabel}
  checkedAt={target.read.checkedAt}
  {reading}
  onrefresh={() => tab.refresh(target.key)}
>
  {#snippet meta()}
    {#if target.host}<span class="selectable font-mono text-[11.5px]">{target.host}</span><span class="text-faint">·</span>{/if}
    <span title={target.scope === "project" ? "Saved in the project's research/targets.toml" : "Saved in your personal targets file"}>{target.scopeLabel}</span>
    <span class="text-faint">·</span>
  {/snippet}
  {#snippet actions()}
    <Button size="sm" variant="ghost" onclick={() => tab.edit(target.name)}><Pencil size={13} /> Edit</Button>
    <Button size="sm" variant="ghost" onclick={() => (removing = true)}><Trash2 size={13} /> Remove</Button>
  {/snippet}
</DetailHeader>

{#if target.vpn}
  <VpnStrip vpn={target.vpn} name={target.name} />
{/if}

{#if target.kind === "slurm"}
  {#if target.cluster}
    <div class="flex flex-col gap-4 transition-opacity {reading ? 'opacity-70' : ''}">
      <Capacity capacity={target.cluster.capacity} partition={target.cluster.partition} />
      <Limits limits={target.cluster.limits} siblings={target.siblings} />
      <Jobs name={target.name} jobs={target.cluster.jobs} recent={target.cluster.recent} />
      <Nodes nodes={target.cluster.nodes} />
      <Storage storage={target.cluster.storage} workdirBytes={target.cluster.workdirBytes} />
    </div>
  {:else}
    <ReadProblem read={target.read} what={target.name} vpn={target.vpn?.client ?? null} onretry={() => tab.refresh(target.key)} skeleton="cluster" />
  {/if}
{:else if target.hostname}
  <div class="flex items-center gap-2.5 rounded-panel border border-success/25 bg-success/5 px-4 py-3 text-[13px]">
    <CircleCheck size={16} class="text-success" />
    <span>Reachable over SSH. The server calls itself <span class="selectable font-mono text-[12.5px]">{target.hostname}</span>.</span>
  </div>
{:else}
  <ReadProblem read={target.read} what={target.name} vpn={target.vpn?.client ?? null} onretry={() => tab.refresh(target.key)} />
{/if}

{#if !blocked}
  {#key target.name}
    <FileBrowser name={target.name} workdir={target.workdir} sshCommand={target.sshCommand} />
  {/key}
{/if}

<Confirm
  bind:open={removing}
  title="Remove {target.name}?"
  detail="Assay forgets this connection ({target.scopeLabel.toLowerCase()}). Runs that used it keep their records, and nothing on the server is touched."
  confirm="Remove"
  keep="Keep it"
  onconfirm={remove}
/>
