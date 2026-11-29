<script lang="ts">
  // Signing a claim off: the value and its run, what Assay checked, how many paths were
  // tried, what the second analyst found, and a note on what the researcher checked.
  import { Check, Info, TriangleAlert } from "@lucide/svelte";
  import { Dialog } from "bits-ui";
  import { commands, type ClaimView, type ExperimentView } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";

  type Props = { open: boolean; claim: ClaimView; experiment: ExperimentView; onsigned: (message: string) => void };
  let { open = $bindable(), claim, experiment, onsigned }: Props = $props();

  let note = $state("");
  let busy = $state(false);
  let error = $state<string>();

  type Line = { icon: "ok" | "info" | "warn"; title: string; detail: string };
  const lines = $derived.by((): Line[] => {
    const run = claim.run ?? "the latest run";
    const found: Line[] = [
      claim.holds
        ? { icon: "ok", title: `Recomputed from ${run}'s own metrics`, detail: `metrics.jsonl gives ${claim.value}, within the claim's tolerance.` }
        : { icon: "warn", title: "It does not hold", detail: claim.problem ?? "" },
    ];
    if (claim.files === "unchanged") {
      found.push({ icon: "ok", title: `Run files unchanged since ${run} ended`, detail: "Its fingerprint matches: nobody edited the metrics or log." });
    } else if (claim.files === "changed") {
      found.push({ icon: "warn", title: `${run}'s files changed after it ended`, detail: "Accept the new files in the Runs tab first, if they are right." });
    }
    const tried = experiment.tried;
    found.push({
      icon: "info",
      title: `Tried ${tried.text}`,
      detail:
        tried.configs > 1
          ? `This number comes from one of ${tried.configs} configurations. The write-up can say so with \\assaytried.`
          : "Only one configuration was tried, so there was nothing to pick from.",
    });
    const second = claim.second;
    if (second && !second.agrees) {
      found.push({
        icon: "warn",
        title: second.value ? `The second analyst got ${second.value}` : "The second analyst could not compute it",
        detail: second.how,
      });
    } else if (second) {
      found.push({ icon: "ok", title: `The second analyst agrees (${second.value})`, detail: second.how });
    }
    return found;
  });

  async function sign() {
    busy = true;
    error = await act(() => commands.findingsSign(claim.cardId, claim.id, note));
    busy = false;
    if (error) return;
    open = false;
    note = "";
    onsigned(`Signed off ${claim.id}.`);
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-40 bg-black/50 backdrop-blur-[2px]" />
    <Dialog.Content
      class="fixed top-1/2 left-1/2 z-50 flex max-h-[calc(100vh-48px)] w-[min(520px,calc(100vw-32px))] -translate-x-1/2 -translate-y-1/2 flex-col gap-4 overflow-y-auto rounded-panel border border-line bg-surface p-5 shadow-panel"
    >
      <div>
        <Dialog.Title class="text-[15px] font-semibold">Sign off {claim.id}</Dialog.Title>
        <Dialog.Description class="mt-0.5 text-[12px] text-muted">
          {claim.tests ? `${claim.tests} · ` : ""}{experiment.title} · {claim.measure}
        </Dialog.Description>
      </div>

      <div class="rounded-lg bg-surface-2 px-3.5 py-3">
        <p class="text-[22px] font-semibold tabular-nums">{claim.value}</p>
        <p class="text-[11.5px] text-muted">from {claim.run ? `run ${claim.run}` : "the latest run"} · tolerance ± {claim.tolerance}</p>
        <code class="selectable mt-1.5 block truncate text-[11.5px] text-muted" title="How the write-up prints it">{claim.macroText}</code>
      </div>

      <ul class="space-y-2.5" aria-label="What Assay checked">
        {#each lines as line (line.title)}
          <li class="flex gap-2.5">
            {#if line.icon === "ok"}<Check size={14} class="mt-0.5 shrink-0 text-success" />
            {:else if line.icon === "info"}<Info size={14} class="mt-0.5 shrink-0 text-info" />
            {:else}<TriangleAlert size={14} class="mt-0.5 shrink-0 text-warning" />{/if}
            <div class="min-w-0">
              <p class="text-[12.5px] font-medium">{line.title}</p>
              {#if line.detail}<p class="text-[11.5px] leading-relaxed text-muted">{line.detail}</p>{/if}
            </div>
          </li>
        {/each}
      </ul>

      <label class="flex flex-col gap-1.5">
        <span class="text-[12px] font-medium">What did you check? (kept with the sign-off)</span>
        <textarea
          bind:value={note}
          rows="3"
          placeholder="Looked at the per-seed curves; r4 is the seed the paper reports."
          class="resize-none rounded-lg border border-line bg-bg px-3 py-2 text-[12.5px] outline-none placeholder:text-faint focus:border-accent/60"
        ></textarea>
      </label>

      {#if error}<p role="alert" class="rounded-md bg-danger/10 px-3 py-2 text-[12.5px] text-danger">{error}</p>{/if}

      <div class="flex items-center gap-2">
        <p class="flex-1 text-[11.5px] text-muted">Signing again is needed if the value or run changes.</p>
        <Dialog.Close>
          {#snippet child({ props })}<Button {...props} variant="ghost">Cancel</Button>{/snippet}
        </Dialog.Close>
        <Button variant="primary" {busy} disabled={!claim.holds} onclick={sign}>Sign off</Button>
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
