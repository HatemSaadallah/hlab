<script lang="ts">
  // An agent's or the researcher's Markdown. The HTML comes from `renderMarkdown`, which
  // never passes raw HTML through; links open in the system browser, not in this window.
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { linkTarget, renderMarkdown } from "./markdown";

  let { text }: { text: string } = $props();
  const html = $derived(renderMarkdown(text));

  function onclick(event: MouseEvent) {
    if (!(event.target instanceof Element) || !event.target.closest("a")) return;
    event.preventDefault();
    const href = linkTarget(event.target);
    if (href) void openUrl(href);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="markdown selectable" {onclick}>{@html html}</div>

<style>
  .markdown {
    overflow-wrap: anywhere;
    line-height: 1.55;
  }
  .markdown > :global(* + *) {
    margin-top: 0.6em;
  }
  .markdown :global(h1),
  .markdown :global(h2),
  .markdown :global(h3),
  .markdown :global(h4) {
    font-weight: 600;
    font-size: 1em;
    margin-top: 1em;
  }
  .markdown :global(h1),
  .markdown :global(h2) {
    font-size: 1.08em;
  }
  .markdown :global(ul),
  .markdown :global(ol) {
    padding-left: 1.3em;
  }
  .markdown :global(ul) {
    list-style: disc;
  }
  .markdown :global(ol) {
    list-style: decimal;
  }
  .markdown :global(li + li) {
    margin-top: 0.2em;
  }
  .markdown :global(a) {
    color: var(--rl-accent);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  .markdown :global(code) {
    font-family: "JetBrains Mono Variable", ui-monospace, monospace;
    font-size: 0.88em;
    background: var(--rl-surface-3);
    border-radius: 4px;
    padding: 0.1em 0.35em;
  }
  .markdown :global(pre) {
    background: var(--rl-bg);
    border: 1px solid var(--rl-line);
    border-radius: 8px;
    padding: 0.7em 0.85em;
    overflow-x: auto;
  }
  .markdown :global(pre code) {
    background: none;
    padding: 0;
    font-size: 0.85em;
  }
  .markdown :global(blockquote) {
    border-left: 2px solid var(--rl-line-strong);
    padding-left: 0.8em;
    color: var(--rl-muted);
  }
  .markdown :global(table) {
    border-collapse: collapse;
    font-size: 0.92em;
    font-variant-numeric: tabular-nums;
    display: block;
    overflow-x: auto;
  }
  .markdown :global(th),
  .markdown :global(td) {
    border: 1px solid var(--rl-line);
    padding: 0.3em 0.6em;
    text-align: left;
  }
  .markdown :global(th) {
    background: var(--rl-surface-2);
    font-weight: 600;
  }
  .markdown :global(hr) {
    border: 0;
    border-top: 1px solid var(--rl-line);
  }
</style>
