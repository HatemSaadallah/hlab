<script lang="ts">
  // This connection's own VPN: whether it is up, and connecting it from here.
  import { Copy, RotateCw, ShieldCheck, ShieldOff, ShieldQuestion, Wifi } from "@lucide/svelte";
  import { commands, type VpnStatus, type VpnView } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import { copy } from "./actions";
  import { clock } from "./clock.svelte";
  import { ago, exact } from "./format";
  import { useTab } from "./tab";

  let { vpn, name }: { vpn: VpnView; name: string } = $props();
  const tab = useTab();
  let connecting = $state(false);

  const looks: Record<VpnStatus, { box: string; icon: string }> = {
    connected: { box: "border-success/25 bg-success/5", icon: "bg-success/15 text-success" },
    direct: { box: "border-success/25 bg-success/5", icon: "bg-success/15 text-success" },
    elsewhere: { box: "border-warning/35 bg-warning/8", icon: "bg-warning/15 text-warning" },
    disconnected: { box: "border-warning/35 bg-warning/8", icon: "bg-warning/15 text-warning" },
    checking: { box: "border-line bg-surface", icon: "bg-info/12 text-info" },
    connecting: { box: "border-info/30 bg-info/5", icon: "bg-info/15 text-info" },
    "not-checked": { box: "border-line bg-surface", icon: "bg-surface-3 text-muted" },
  };
  const look = $derived(looks[vpn.status]);
  const busy = $derived(vpn.status === "checking" || vpn.status === "connecting");

  async function connect() {
    connecting = true;
    await tab.run(() => commands.computeConnectVpn(name));
    connecting = false;
  }

  async function copyCommand() {
    if (!vpn.connectCommand) return;
    const error = await copy(vpn.connectCommand);
    tab.flash(error ?? "Copied the VPN command. Run it in a terminal, then press Check again.", Boolean(error));
  }
</script>

<div class="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-panel border px-4 py-3 {look.box}" aria-live="polite" aria-label="VPN">
  <span class="grid size-8 shrink-0 place-items-center rounded-lg {look.icon}">
    {#if vpn.status === "connected"}<ShieldCheck size={16} />
    {:else if vpn.status === "direct"}<Wifi size={16} />
    {:else if busy}<RotateCw size={15} class="animate-spin" />
    {:else if vpn.status === "not-checked"}<ShieldQuestion size={16} />
    {:else}<ShieldOff size={16} />{/if}
  </span>
  <div class="min-w-[200px] flex-1">
    <p class="text-[13px] font-medium">{vpn.headline}</p>
    <p class="text-[12px] leading-relaxed text-muted">
      {#if vpn.detail}{vpn.detail}{/if}
      {#if vpn.checkedAt && !busy}<span class="text-faint" title={exact(vpn.checkedAt)}> · checked {ago(vpn.checkedAt, clock.now)}</span>{/if}
    </p>
  </div>
  <div class="flex flex-wrap items-center gap-1.5">
    {#if vpn.canConnect}
      <Button size="sm" variant="primary" busy={connecting} onclick={connect}>Connect VPN</Button>
    {/if}
    {#if vpn.connectCommand}
      <Button size="sm" variant="ghost" onclick={copyCommand} title={vpn.connectCommand}><Copy size={13} /> Copy command</Button>
    {/if}
    <Button size="sm" variant="ghost" disabled={busy} onclick={() => tab.run(() => commands.computeCheckVpn(name))}>Check again</Button>
  </div>
</div>
