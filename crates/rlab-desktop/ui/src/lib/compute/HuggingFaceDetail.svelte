<script lang="ts">
  // The Hugging Face account whose token is saved on this computer.
  import { Copy, ExternalLink, KeyRound, Package } from "@lucide/svelte";
  import type { HuggingFaceDetail } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Panel from "$lib/ui/Panel.svelte";
  import { copy, openLink } from "./actions";
  import DetailHeader from "./DetailHeader.svelte";
  import HfCompute from "./HfCompute.svelte";
  import ReadProblem from "./ReadProblem.svelte";
  import { useTab } from "./tab";

  let { detail }: { detail: HuggingFaceDetail } = $props();
  const tab = useTab();
  const SIGN_IN = "hf auth login";

  async function open(url: string) {
    const problem = await openLink(url);
    if (problem) tab.flash(problem, true);
  }

  async function copySignIn() {
    const problem = await copy(SIGN_IN);
    tab.flash(problem ?? `Copied “${SIGN_IN}”. Run it in a terminal, then press Refresh.`, Boolean(problem));
  }
</script>

<DetailHeader icon={Package} title="Hugging Face" checkedAt={detail.read.checkedAt} reading={detail.read.state === "reading"} onrefresh={() => tab.refresh("hugging-face")}>
  {#snippet meta()}
    {#if detail.account}<span>Signed in as {detail.account.username}</span><span class="text-faint">·</span>{/if}
  {/snippet}
</DetailHeader>

{#if detail.account}
  {@const account = detail.account}
  <Panel title="Your repositories">
    {#snippet actions()}<Button size="sm" onclick={() => open(account.url)}>Open on Hugging Face <ExternalLink size={12} /></Button>{/snippet}
    <div class="grid grid-cols-3 gap-3">
      {#each [["Models", account.models], ["Datasets", account.datasets], ["Spaces", account.spaces]] as [label, value] (label)}
        <div class="rounded-lg border border-line bg-surface-2 px-3 py-2.5">
          <p class="text-[12px] text-muted">{label}</p>
          <p class="text-[20px] font-semibold tabular-nums">{value}</p>
        </div>
      {/each}
    </div>
    <div class="mt-4 flex flex-wrap items-center gap-2 text-[12px] text-muted">
      Organizations
      {#each account.organizations as org (org)}<Badge>{org}</Badge>{:else}<span class="text-faint">none</span>{/each}
    </div>
  </Panel>
  {#if detail.compute}
    <HfCompute compute={detail.compute} />
  {:else if detail.computeError}
    <p role="alert" class="rounded-panel border border-danger/30 bg-danger/5 p-4 text-[12.5px] text-danger">Assay could not read Hugging Face's jobs and prices: {detail.computeError}</p>
  {/if}
{:else if detail.read.state === "ready"}
  <Panel>
    <EmptyState icon={KeyRound} title="No Hugging Face token on this computer" detail="Sign in once in a terminal; Assay then reads the account with the token Hugging Face's tools save.">
      <div class="mt-2 flex items-center gap-2">
        <code class="rounded-md bg-surface-2 px-2 py-1 font-mono text-[12px]">{SIGN_IN}</code>
        <Button size="sm" variant="ghost" onclick={copySignIn}><Copy size={13} /> Copy</Button>
      </div>
    </EmptyState>
  </Panel>
{:else}
  <ReadProblem read={detail.read} what="your Hugging Face account" via="from huggingface.co" vpn={null} onretry={() => tab.refresh("hugging-face")} />
{/if}
