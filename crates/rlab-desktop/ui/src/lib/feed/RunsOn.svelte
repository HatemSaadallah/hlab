<script lang="ts">
  // Which backend the substep's agent runs on. A running agent moves when its turn ends.
  import { commands, type Backend, type SubstepRunsOn } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";

  let { cardId, runsOn }: { cardId: string; runsOn: SubstepRunsOn } = $props();
  let error = $state<string>();
  let choosing = $state<Backend>();

  async function choose(backend: Backend) {
    if (backend === runsOn.current) return;
    choosing = backend;
    error = await act(() => commands.setSubstepBackend(cardId, backend));
    choosing = undefined;
  }
</script>

<div class="flex flex-col items-end gap-1">
  <div class="flex items-center gap-2">
    <span class="text-[12px] text-muted">Runs on</span>
    <div role="radiogroup" aria-label="Runs on" class="flex rounded-lg border border-line bg-surface-2 p-0.5">
      {#each runsOn.options as option (option.backend)}
        {@const current = option.backend === runsOn.current}
        <button
          type="button"
          role="radio"
          aria-checked={current}
          class="rounded-md px-2.5 py-0.5 text-[12px] font-medium transition-colors {current
            ? 'bg-surface-3 text-text shadow-[0_0_0_1px_var(--rl-line-strong)]'
            : 'text-muted hover:text-text'} {choosing === option.backend ? 'animate-pulse' : ''}"
          onclick={() => choose(option.backend)}
        >
          {option.label}
        </button>
      {/each}
    </div>
  </div>
  {#if runsOn.pending}<p class="text-[11.5px] text-agent">{runsOn.pending}</p>{/if}
  {#if error}<p role="alert" class="max-w-xs text-right text-[11.5px] text-danger">{error}</p>{/if}
</div>
