<script lang="ts">
  // Each claim with what backs it: recomputed from its run, run files unchanged, the
  // second analyst's value, and the researcher's sign-off.
  import { commands, type ClaimView, type ExperimentView } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import Button from "$lib/ui/Button.svelte";
  import { signedAt } from "./look";
  import SignOffDialog from "./SignOffDialog.svelte";

  type Props = { claims: ClaimView[]; experiment: ExperimentView; onresult: (text: string, failed: boolean) => void };
  let { claims, experiment, onresult }: Props = $props();

  let signing = $state<ClaimView | null>(null);
  let open = $state(false);

  function startSigning(claim: ClaimView) {
    signing = claim;
    open = true;
  }

  async function withdraw(claim: ClaimView) {
    const error = await act(() => commands.findingsWithdraw(claim.cardId, claim.id));
    onresult(error ?? `${claim.id} is no longer signed off.`, error !== undefined);
  }

  const files = { unchanged: "✓ run files unchanged", changed: "! run files changed", "not-sealed": "run not sealed yet", "no-run": "no run cited" } as const;
  const head = "px-3 py-2 text-left text-[11.5px] font-normal whitespace-nowrap text-muted";
</script>

<div class="overflow-x-auto rounded-lg border border-line">
  <table class="w-full border-collapse text-[12.5px]">
    <thead>
      <tr class="border-b border-line">
        <th class={head}>Claim</th>
        <th class={head}>Value</th>
        <th class={head}>Checked</th>
        <th class={head}>Second analyst</th>
        <th class="{head} text-right">Sign-off</th>
      </tr>
    </thead>
    <tbody>
      {#each claims as claim (claim.id)}
        <tr class="group border-b border-line last:border-b-0">
          <td class="px-3 py-2">
            <p class="font-medium">{claim.id}</p>
            <p class="text-[11.5px] text-muted">{claim.measure}</p>
          </td>
          <td class="px-3 py-2 whitespace-nowrap">
            <p class="font-medium tabular-nums">{claim.value}</p>
            <p class="text-[11.5px] text-muted">{claim.run ? `from ${claim.run}` : "latest run"}</p>
          </td>
          <td class="px-3 py-2 whitespace-nowrap">
            {#if claim.holds}<p class="text-success">✓ recomputed</p>
            {:else}<p class="text-danger" title={claim.problem ?? undefined}>! does not hold</p>{/if}
            <p class="text-[11.5px] {claim.files === 'unchanged' ? 'text-success' : claim.files === 'changed' ? 'text-danger' : 'text-muted'}">{files[claim.files]}</p>
          </td>
          <td class="px-3 py-2 whitespace-nowrap">
            {#if !claim.second}<span class="text-faint">not asked</span>
            {:else if claim.second.agrees}<span class="text-success" title={claim.second.how}>✓ {claim.second.value}</span>
            {:else}
              <p class="text-warning" title={claim.second.how}>! {claim.second.value ?? "could not compute"}</p>
              {#if claim.second.runs.length}<p class="text-[11px] text-muted">used {claim.second.runs.join(", ")}</p>{/if}
            {/if}
          </td>
          <td class="px-3 py-2 text-right">
            {#if claim.signed}
              <span class="inline-flex items-center gap-1.5">
                <button
                  type="button"
                  class="text-[11.5px] text-muted opacity-0 group-hover:opacity-100 hover:text-text focus-visible:opacity-100"
                  onclick={() => withdraw(claim)}>Withdraw</button
                >
                <span title={claim.signed.note ?? "Signed off"}><Badge tone="success">Signed off {signedAt(claim.signed.signedMs ?? 0)}</Badge></span>
              </span>
            {:else}
              <Button size="sm" disabled={!claim.holds} title={claim.holds ? undefined : "A claim that does not hold cannot be signed off"} onclick={() => startSigning(claim)}>Sign off…</Button>
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

{#if signing}
  <SignOffDialog bind:open claim={signing} {experiment} onsigned={(text) => onresult(text, false)} />
{/if}
