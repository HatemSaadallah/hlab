<script lang="ts">
  // The latest check: overall outcome, then each checker's summary and findings, worst first.
  import { CircleCheckBig, CircleX, FileSearch, Wrench } from "@lucide/svelte";
  import type { VerdictView } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import { severity } from "./look";

  let { verdict }: { verdict: VerdictView } = $props();
  let showReviewed = $state(false);

  const counts = $derived(
    [
      { count: verdict.blockers, key: "blocker" as const },
      { count: verdict.majors, key: "major" as const },
      { count: verdict.minors, key: "minor" as const },
    ].filter((entry) => entry.count > 0),
  );
</script>

<section class="rounded-panel border bg-surface shadow-panel {verdict.passed ? 'border-success/30' : 'border-danger/30'}" aria-label="Latest verdict">
  <header class="flex flex-wrap items-center gap-3 border-b border-line px-4 py-3">
    {#if verdict.passed}<CircleCheckBig size={18} class="text-success" />{:else}<CircleX size={18} class="text-danger" />{/if}
    <h3 class="min-w-0 flex-1 text-[14px] font-semibold">{verdict.title}</h3>
    {#each counts as entry (entry.key)}
      <Badge tone={severity[entry.key].tone}>{entry.count} {severity[entry.key].label.toLowerCase()}</Badge>
    {/each}
  </header>

  {#each verdict.checkers as checker (checker.checker)}
    <div class="border-b border-line px-4 py-3 last:border-b-0">
      <div class="mb-1.5 flex items-center gap-2">
        <span class="text-[13px] font-semibold">{checker.checker}</span>
        <Badge tone={checker.passed ? "success" : "danger"}>{checker.passed ? "Passed" : "Failed"}</Badge>
      </div>
      <p class="selectable max-w-3xl text-[13px] leading-relaxed text-text/90">{checker.summary}</p>
      {#if checker.findings.length > 0}
        <ol class="mt-3 flex flex-col gap-2">
          {#each checker.findings as finding, index (index)}
            {@const look = severity[finding.severity]}
            <li class="rounded-lg border border-line bg-surface-2/50 p-3">
              <div class="mb-1 flex flex-wrap items-center gap-2">
                <Badge tone={look.tone}>{look.label}</Badge>
                <code class="selectable truncate font-mono text-[12px] text-muted" title={finding.file}>{finding.file}{finding.line !== null ? `:${finding.line}` : ""}</code>
              </div>
              <p class="selectable text-[13px] leading-relaxed">{finding.message}</p>
              {#if finding.fix}
                <p class="selectable mt-2 flex gap-2 rounded-md bg-surface px-2.5 py-2 text-[12.5px] text-muted">
                  <Wrench size={13} class="mt-0.5 shrink-0 text-faint" />
                  <span><span class="font-medium text-text">Suggested fix:</span> {finding.fix}</span>
                </p>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    </div>
  {/each}

  {#if verdict.reviewed.length > 0}
    <div class="px-4 py-2.5">
      <button type="button" class="flex items-center gap-1.5 text-[12px] text-muted hover:text-text" aria-expanded={showReviewed} onclick={() => (showReviewed = !showReviewed)}>
        <FileSearch size={13} />Reviewed {verdict.reviewed.length} {verdict.reviewed.length === 1 ? "file" : "files"}
      </button>
      {#if showReviewed}
        <ul class="selectable mt-1.5 flex flex-col gap-0.5 pl-5 font-mono text-[11.5px] text-muted">
          {#each verdict.reviewed as file (file)}<li>{file}</li>{/each}
        </ul>
      {/if}
    </div>
  {/if}
</section>
