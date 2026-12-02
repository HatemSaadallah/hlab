<script lang="ts">
  // The Kaggle account the kaggle CLI is signed in to: its notebooks and datasets.
  import { ExternalLink, NotebookPen } from "@lucide/svelte";
  import type { KaggleDetail, KaggleEntry } from "$lib/ipc/bindings";
  import Button from "$lib/ui/Button.svelte";
  import Panel from "$lib/ui/Panel.svelte";
  import { openLink } from "./actions";
  import { clock } from "./clock.svelte";
  import DetailHeader from "./DetailHeader.svelte";
  import { ago, bytes, kaggleTime } from "./format";
  import ReadProblem from "./ReadProblem.svelte";
  import { useTab } from "./tab";

  let { detail }: { detail: KaggleDetail } = $props();
  const tab = useTab();

  async function open(url: string) {
    const problem = await openLink(url);
    if (problem) tab.flash(problem, true);
  }

  function when(entry: KaggleEntry): string {
    const at = kaggleTime(entry.when);
    return at == null ? entry.when : ago(at, clock.now);
  }
</script>

{#snippet list(title: string, entries: KaggleEntry[], verb: string, empty: string)}
  <Panel {title} subtitle={`${entries.length}`}>
    {#if entries.length === 0}
      <p class="text-[12.5px] text-muted">{empty}</p>
    {:else}
      <ul class="-mx-1.5">
        {#each entries as entry (entry.url)}
          <li>
            <button type="button" class="group flex w-full items-center gap-3 rounded-md px-1.5 py-1.5 text-left text-[12.5px] hover:bg-surface-2" onclick={() => open(entry.url)}>
              <span class="min-w-0 flex-1 truncate" title={entry.title}>{entry.title}</span>
              {#if entry.sizeBytes != null}<span class="text-[11.5px] text-faint tabular-nums">{bytes(entry.sizeBytes)}</span>{/if}
              <span class="text-[11.5px] text-muted" title={entry.when}>{verb} {when(entry)}</span>
              <ExternalLink size={12} class="text-faint opacity-0 group-hover:opacity-100" />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </Panel>
{/snippet}

<DetailHeader icon={NotebookPen} title="Kaggle" checkedAt={detail.read.checkedAt} reading={detail.read.state === "reading"} onrefresh={() => tab.refresh("kaggle")}>
  {#snippet meta()}
    {#if detail.data}
      <span>{detail.data.username ? `Signed in as ${detail.data.username} through the kaggle CLI` : "The kaggle CLI's settings name no user"}</span><span class="text-faint">·</span>
    {/if}
  {/snippet}
</DetailHeader>

{#if detail.data}
  {@const data = detail.data}
  <Panel title="Weekly GPU and TPU hours">
    <div class="flex flex-wrap items-center gap-3">
      <p class="min-w-[220px] flex-1 text-[12.5px] leading-relaxed text-muted">Kaggle shows how many accelerator hours are left this week only on its website, not to tools.</p>
      <Button size="sm" onclick={() => open(data.settingsUrl)}>Open Kaggle settings <ExternalLink size={12} /></Button>
    </div>
  </Panel>
  {@render list("Notebooks", data.notebooks, "ran", "No notebooks yet.")}
  {@render list("Datasets", data.datasets, "updated", "No datasets yet.")}
{:else}
  <ReadProblem read={detail.read} what="your Kaggle account" via="with the kaggle CLI" vpn={null} onretry={() => tab.refresh("kaggle")} />
{/if}
