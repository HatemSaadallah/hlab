<script lang="ts">
  // Claude MCP tab: the researcher's own MCP servers and what a session actually gets.
  import { CircleAlert, Plug } from "@lucide/svelte";
  import { commands, type SettingsView } from "$lib/ipc/bindings";
  import { Check } from "../check.svelte";
  import CodeEditor from "../parts/CodeEditor.svelte";
  import SaveBar from "../parts/SaveBar.svelte";
  import Section from "../parts/Section.svelte";
  import type { SettingsSession } from "../session.svelte";

  let { session, view }: { session: SettingsSession; view: SettingsView } = $props();
  const checked = new Check(
    () => session.drafts?.mcp.value,
    () => commands.settingsCheckMcp(session.drafts!.mcp.value),
  );
  const problem = $derived(checked.result?.problem);
  const preview = $derived(checked.result?.preview ?? view.mcp.preview);
  const placeholder = '{\n  "filesystem": {\n    "command": "npx",\n    "args": ["-y", "@modelcontextprotocol/server-filesystem", "."]\n  }\n}';

  const blocked = $derived(Boolean(problem) || Boolean(view.mcp.locked));

  function save() {
    if (!blocked) void session.save("mcp");
  }
</script>

<div class="space-y-4">
  {#if view.mcp.locked}
    <div class="flex items-start gap-3 rounded-panel border border-danger/30 bg-danger/10 px-4 py-3 text-[12.5px]" role="alert">
      <CircleAlert size={16} class="mt-0.5 shrink-0 text-danger" />
      <div class="min-w-0 flex-1 space-y-1">
        <p class="font-medium text-danger">Saving is off, so your MCP servers and other personal settings are not replaced.</p>
        <p class="selectable text-muted">{view.mcp.locked}</p>
      </div>
    </div>
  {/if}
  <Section
    title="Your MCP servers"
    icon={Plug}
    detail="Extra tools for every Claude Code session, as a JSON object of servers. Each needs a command or a url. They are saved in your personal settings, not the project."
  >
    <CodeEditor label="MCP servers as JSON" bind:value={session.drafts!.mcp.value} rows={12} invalid={Boolean(problem)} {placeholder} onsubmit={save} />
    {#if problem}
      <p class="flex items-center gap-1.5 text-[12px] text-danger" role="alert"><CircleAlert size={13} />{problem}</p>
    {:else}
      <p class="text-[12px] text-muted">The name <code class="font-mono text-text">Assay</code> is reserved for Assay's own server.</p>
    {/if}
    {#snippet footer()}
      <SaveBar
        label="Save MCP servers"
        shortcut="Ctrl+Enter"
        dirty={session.dirty("mcp")}
        stale={session.stale("mcp")}
        busy={session.busy === "mcp"}
        {blocked}
        notice={session.notices.mcp}
        onsave={save}
        ondiscard={() => session.discard("mcp")}
      />
    {/snippet}
  </Section>

  <Section
    title="What a session gets"
    detail={view.mcp.card
      ? `The MCP configuration Assay gives a session on ${view.mcp.card}, with your servers as typed above.`
      : "The MCP configuration Assay gives a session, with your servers as typed above. Select a card to see its own."}
  >
    <pre class="selectable max-h-72 overflow-auto rounded-lg border border-line bg-bg px-3.5 py-3 font-mono text-[12px] leading-5 text-muted">{preview}</pre>
  </Section>
</div>
