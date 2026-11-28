<script lang="ts">
  // A run's last logged values: per-layer metrics as one row with a column per layer,
  // other metrics as name and value, with min and max only when logged more than once.
  import type { MetricGroup } from "$lib/ipc/bindings";

  let { groups }: { groups: MetricGroup[] } = $props();

  const head = "px-2 py-1.5 text-[11px] font-medium tracking-wide text-faint";
  const cell = "px-2 py-1 text-right tabular-nums";
</script>

<div class="flex flex-col gap-4">
  {#each groups as group (group.id)}
    <section aria-label={group.title}>
      <h4 class="mb-1.5 text-[12px] font-semibold text-muted">{group.title}</h4>
      {#each group.layered as table, index (index)}
        <div class="mb-2 overflow-x-auto rounded-lg border border-line">
          <table class="w-full border-collapse text-[12.5px]">
            <thead class="bg-surface-2">
              <tr>
                <th class="{head} text-left uppercase">Metric</th>
                {#each table.columns as column (column)}<th class="{head} text-right font-mono">{column}</th>{/each}
              </tr>
            </thead>
            <tbody>
              {#each table.rows as row (row.name)}
                <tr class="border-t border-line hover:bg-surface-2/60">
                  <th scope="row" class="px-2 py-1 text-left font-mono text-[12px] font-normal whitespace-nowrap text-text/90">{row.name}</th>
                  {#each row.cells as value, column (column)}
                    <td class={cell} title={value?.hint ?? undefined}>
                      {#if value}<span class={value.hint ? "underline decoration-line-strong decoration-dotted underline-offset-4" : ""}>{value.text}</span>{:else}<span class="text-faint">—</span>{/if}
                    </td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/each}
      {#if group.scalars.length > 0}
        {@const spread = group.scalars.some((row) => row.samples > 1)}
        <div class="overflow-x-auto rounded-lg border border-line">
          <table class="w-full border-collapse text-[12.5px]">
            <thead class="bg-surface-2">
              <tr>
                <th class="{head} text-left uppercase">Metric</th>
                <th class="{head} text-right uppercase">{spread ? "Last" : "Value"}</th>
                {#if spread}
                  <th class="{head} text-right uppercase">Min</th>
                  <th class="{head} text-right uppercase">Max</th>
                  <th class="{head} text-right uppercase">Samples</th>
                {/if}
              </tr>
            </thead>
            <tbody>
              {#each group.scalars as row (row.name)}
                <tr class="border-t border-line hover:bg-surface-2/60">
                  <th scope="row" class="px-2 py-1 text-left font-mono text-[12px] font-normal whitespace-nowrap text-text/90">{row.name}</th>
                  <td class="{cell} font-medium">{row.last}</td>
                  {#if spread}
                    <td class="{cell} text-muted">{row.min ?? ""}</td>
                    <td class="{cell} text-muted">{row.max ?? ""}</td>
                    <td class="{cell} text-faint">{row.samples > 1 ? row.samples : ""}</td>
                  {/if}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {/each}
</div>
