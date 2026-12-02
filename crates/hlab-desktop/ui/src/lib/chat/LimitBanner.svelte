<script lang="ts">
  // The usage limit is reached (carry on with another backend, or snooze until it resets),
  // or the session is snoozed.
  import { AlarmClock, Gauge } from "@lucide/svelte";
  import { commands, type AgentAction, type LimitView } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import { clock } from "./clock.svelte";
  import { clockTime, exactTime, timeLeft } from "./time";

  let { cardId, limit }: { cardId: string; limit: LimitView } = $props();

  let busy = $state<string>();
  let error = $state<string>();

  async function run(key: string, action: AgentAction) {
    busy = key;
    error = await act(() => commands.agentAction(cardId, action));
    busy = undefined;
  }
</script>

{#if limit.kind === "snoozed"}
  <section class="flex items-center gap-3 rounded-xl border border-line bg-surface-2 p-3" aria-label="Snoozed">
    <AlarmClock size={16} class="shrink-0 text-muted" />
    <p class="min-w-0 flex-1 text-[12.5px]">
      Snoozed. It resumes by itself in
      <span class="font-medium tabular-nums" title={limit.until != null ? exactTime(limit.until) : undefined}>{limit.until != null ? timeLeft(limit.until, clock.now) : "a moment"}</span>.
    </p>
    <Button size="sm" busy={busy === "cancel"} onclick={() => run("cancel", { kind: "cancel-snooze" })}>Cancel snooze</Button>
  </section>
{:else}
  <section class="rounded-xl border border-danger/35 bg-danger/[0.06] p-3.5" aria-label="Usage limit reached">
    <p class="flex items-center gap-2 text-[13px] font-semibold">
      <Gauge size={15} class="text-danger" />
      Your {limit.backend} usage limit is reached.
    </p>
    {#if limit.resetsAt != null}
      <p class="mt-0.5 pl-6 text-[12.5px] text-muted tabular-nums" title={exactTime(limit.resetsAt)}>
        It resets at {clockTime(limit.resetsAt)}, in {timeLeft(limit.resetsAt, clock.now)}.
      </p>
    {/if}
    <p class="mt-2 pl-6 text-[12px] text-muted">{limit.detail}</p>
    <div class="mt-3 flex flex-wrap gap-2 pl-6">
      {#each limit.options as option, index (option.backend)}
        {@const limited = option.atLimitUntil != null}
        <Button
          size="sm"
          variant={index === 0 && !limited ? "primary" : "secondary"}
          busy={busy === option.backend}
          title={limited ? `${option.label} is at its usage limit too` : undefined}
          onclick={() => run(option.backend, { kind: "continue-with", backend: option.backend })}
        >
          Use {option.label}
          {#if limited}
            <span class="font-normal text-warning tabular-nums">
              · also at its limit{option.atLimitUntil ? ` until ${clockTime(option.atLimitUntil)}` : ""}
            </span>
          {/if}
        </Button>
      {/each}
      <Button
        size="sm"
        variant="ghost"
        disabled={limit.resetsAt == null}
        title={limit.resetsAt == null ? "The reset time is not known yet" : undefined}
        busy={busy === "snooze"}
        onclick={() => run("snooze", { kind: "snooze" })}
      >
        Snooze until reset
      </Button>
    </div>
    {#if error}<p role="alert" class="mt-2 pl-6 text-[12px] text-danger">{error}</p>{/if}
  </section>
{/if}
