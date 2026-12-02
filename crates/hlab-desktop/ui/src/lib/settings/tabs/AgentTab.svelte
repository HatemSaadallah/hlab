<script lang="ts">
  // Agent tab: who does the work, with which model, how freely, how many at once, how it
  // is paid for, and the accounts behind it.
  import { Bot, CreditCard, KeyRound, RefreshCw, SlidersHorizontal, Sparkles, TriangleAlert } from "@lucide/svelte";
  import { commands, type AgentForm, type SettingsChoice, type SettingsView } from "$lib/ipc/bindings";
  import { ui } from "$lib/shell/ui.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import { Check } from "../check.svelte";
  import Field from "../parts/Field.svelte";
  import SaveBar from "../parts/SaveBar.svelte";
  import Section from "../parts/Section.svelte";
  import Segmented from "../parts/Segmented.svelte";
  import Stepper from "../parts/Stepper.svelte";
  import TextInput from "../parts/TextInput.svelte";
  import type { SettingsSession } from "../session.svelte";
  import AccountRows from "./AccountRows.svelte";
  import UsageMeters from "./UsageMeters.svelte";

  let { session, view }: { session: SettingsSession; view: SettingsView } = $props();
  const form = $derived(session.drafts!.agent.value as AgentForm);
  const choices = $derived(view.agent.choices);
  const problems = new Check(
    () => session.drafts?.agent.value,
    () => commands.settingsCheckAgent(session.drafts!.agent.value),
  );
  const invalid = $derived(Boolean(problems.result?.model || problems.result?.apiKeyCommand));
  const blocked = $derived(invalid || Boolean(view.agent.locked) || Boolean(view.agent.personalProblem) || !view.project);
  let accounts = $state<ReturnType<typeof AccountRows>>();
  let refreshing = $state(false);

  const billing: SettingsChoice<"subscription" | "api">[] = [
    { value: "subscription", label: "Claude subscription", hint: "Sessions count against your Claude plan's usage limits." },
    { value: "api", label: "Anthropic API key", hint: "Sessions are billed to your API key. The key itself never goes into the project." },
  ];

  function save() {
    if (!blocked) void session.save("agent");
  }

  async function refreshAccounts() {
    refreshing = true;
    await accounts?.refreshAll();
    refreshing = false;
  }
</script>

<div class="space-y-4">
  {#if view.agent.locked}
    <div class="flex items-start gap-3 rounded-panel border border-danger/30 bg-danger/10 px-4 py-3 text-[12.5px]" role="alert">
      <TriangleAlert size={16} class="mt-0.5 shrink-0 text-danger" />
      <div class="min-w-0 flex-1 space-y-1">
        <p class="font-medium text-danger">Saving is off, so your agent settings are not replaced with defaults.</p>
        <p class="selectable text-muted">{view.agent.locked}</p>
      </div>
      <button type="button" class="shrink-0 font-medium text-danger underline-offset-2 hover:underline" onclick={() => (ui.settingsTab = "project")}>
        Fix it in Project
      </button>
    </div>
  {:else if view.agent.personalProblem}
    <div class="flex items-start gap-3 rounded-panel border border-danger/30 bg-danger/10 px-4 py-3 text-[12.5px]" role="alert">
      <TriangleAlert size={16} class="mt-0.5 shrink-0 text-danger" />
      <div class="min-w-0 flex-1 space-y-1">
        <p class="font-medium text-danger">Saving is off, so your personal settings are not replaced with defaults.</p>
        <p class="selectable text-muted">{view.agent.personalProblem}</p>
      </div>
    </div>
  {:else if !view.project}
    <p class="rounded-panel border border-line bg-surface-2 px-4 py-3 text-[12.5px] text-muted">
      Open a research project to change its agent settings. Accounts work without one.
    </p>
  {/if}

  <Section title="Runs on" icon={Bot} detail="The agent that does substep work and leads the project. A substep can choose another.">
    <Segmented label="Runs on" choices={choices.backends} bind:value={session.drafts!.agent.value.runsOn} />
  </Section>

  <Section title="Models" icon={Sparkles} detail="Which model each agent starts new sessions with.">
    <Field label="Claude Code" for="claude-model" hint="Pick an alias, or type a full model ID." error={problems.result?.model}>
      {#snippet aside()}{#if form.runsOn === "claude"}<Badge tone="accent">In use</Badge>{/if}{/snippet}
      <div class="flex flex-wrap gap-1.5">
        {#each choices.claudeModels as model (model.value)}
          <button
            type="button"
            class="h-7 rounded-full border px-3 text-[12.5px] font-medium transition-colors {form.model === model.value
              ? 'border-accent/60 bg-accent/15 text-accent'
              : 'border-line text-muted hover:border-line-strong hover:text-text'}"
            aria-pressed={form.model === model.value}
            onclick={() => (session.drafts!.agent.value.model = model.value)}>{model.label}</button
          >
        {/each}
      </div>
      <TextInput id="claude-model" mono bind:value={session.drafts!.agent.value.model} invalid={Boolean(problems.result?.model)} onsubmit={save} />
    </Field>
    <div class="grid gap-5 sm:grid-cols-2">
      <Field label="Codex" for="codex-model" hint="Blank uses your ChatGPT account's default.">
        {#snippet aside()}{#if form.runsOn === "codex"}<Badge tone="accent">In use</Badge>{/if}{/snippet}
        <TextInput id="codex-model" mono placeholder="Account default" bind:value={session.drafts!.agent.value.codexModel} onsubmit={save} />
      </Field>
      <Field label="AGY" for="agy-model" hint="Blank uses Antigravity's default.">
        {#snippet aside()}{#if form.runsOn === "agy"}<Badge tone="accent">In use</Badge>{/if}{/snippet}
        <TextInput id="agy-model" mono placeholder="Antigravity default" bind:value={session.drafts!.agent.value.agyModel} onsubmit={save} />
      </Field>
    </div>
  </Section>

  <Section title="How agents work" icon={SlidersHorizontal}>
    <Field label="Effort" hint="Claude and Codex only.">
      <Segmented label="Effort" choices={choices.efforts} bind:value={session.drafts!.agent.value.effort} />
    </Field>
    <Field label="Permissions">
      <Segmented label="Permissions" choices={choices.permissions} bind:value={session.drafts!.agent.value.permissionMode} />
    </Field>
    <Field label="Agents at once" hint="More agents wait in a queue until one finishes.">
      <Stepper
        label="Agents at once"
        display={`${form.maxSessions}`}
        atMin={form.maxSessions <= 1}
        atMax={form.maxSessions >= choices.maxSessions}
        down={() => (session.drafts!.agent.value.maxSessions = Math.max(1, form.maxSessions - 1))}
        up={() => (session.drafts!.agent.value.maxSessions = Math.min(choices.maxSessions, form.maxSessions + 1))}
      />
    </Field>
  </Section>

  <Section title="Billing" icon={CreditCard} detail="How Claude Code sessions are paid for.">
    <Segmented
      label="Billing"
      choices={billing}
      bind:value={() => (form.useApiKey ? "api" : "subscription"), (next) => (session.drafts!.agent.value.useApiKey = next === "api")}
    />
    <Field
      label="API-key helper command"
      for="api-key-command"
      hint="A command that prints the key when Claude starts. Saved only in your personal settings."
      error={problems.result?.apiKeyCommand}
    >
      {#snippet aside()}<KeyRound size={12} class="text-faint" />{/snippet}
      <TextInput
        id="api-key-command"
        mono
        placeholder="e.g. pass show anthropic/api-key"
        bind:value={session.drafts!.agent.value.apiKeyCommand}
        invalid={Boolean(problems.result?.apiKeyCommand)}
        onsubmit={save}
      />
    </Field>
  </Section>

  <Section title="Accounts and sign-in" detail="Who each agent signs in as. Changes here apply at once.">
    {#snippet aside()}
      <button
        type="button"
        class="inline-flex h-7 items-center gap-1.5 rounded-md px-2 text-[12.5px] font-medium text-muted hover:bg-surface-2 hover:text-text"
        onclick={refreshAccounts}
        disabled={refreshing}
      >
        <RefreshCw size={13} class={refreshing ? "animate-spin" : ""} />Refresh all
      </button>
    {/snippet}
    <AccountRows bind:this={accounts} />
    <Field label="Claude usage limits">
      <UsageMeters />
    </Field>
  </Section>

  <div class="sticky bottom-0 -mx-1 rounded-panel border border-line bg-surface/95 px-4 py-3 shadow-panel backdrop-blur">
    <SaveBar
      label="Save agent settings"
      shortcut="Ctrl+S"
      dirty={session.dirty("agent")}
      stale={session.stale("agent")}
      busy={session.busy === "agent"}
      {blocked}
      notice={session.notices.agent}
      onsave={save}
      ondiscard={() => session.discard("agent")}
    />
  </div>
</div>
