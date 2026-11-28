<script lang="ts">
  // Each node of the partition: its state, how busy its CPUs are, and which GPUs are free.
  import type { NodeView } from "$lib/ipc/bindings";
  import Badge from "$lib/ui/Badge.svelte";
  import Panel from "$lib/ui/Panel.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import Bar from "./Bar.svelte";
  import { bytes, tone } from "./format";

  let { nodes }: { nodes: NodeView[] } = $props();
</script>

<Panel title="Nodes" subtitle="{nodes.length} on this partition">
  <div class="-mx-1 overflow-x-auto">
    <table class="w-full text-[12.5px]">
      <thead>
        <tr class="text-left text-[11.5px] text-faint">
          <th class="px-1.5 pb-2 font-medium">Node</th>
          <th class="px-1.5 pb-2 font-medium">CPUs</th>
          <th class="px-1.5 pb-2 font-medium">Memory free</th>
          <th class="px-1.5 pb-2 font-medium">GPUs free</th>
        </tr>
      </thead>
      <tbody class="divide-y divide-line">
        {#each nodes as node (node.name)}
          <tr>
            <td class="px-1.5 py-2 align-middle">
              <span class="flex items-center gap-1.5" title="Slurm state: {node.state}">
                <StatusDot tone={tone[node.tone]} />
                <span class="min-w-0">
                  <span class="block font-mono text-[12px]">{node.name}</span>
                  {#if node.tone !== "good"}<span class="block text-[10.5px] leading-tight text-danger">{node.state}</span>{/if}
                </span>
              </span>
            </td>
            <td class="px-1.5 py-2 align-middle">
              <span class="flex items-center gap-1.5 whitespace-nowrap tabular-nums">
                <Bar class="w-10 shrink-0" share={node.cpusTotal > 0 ? node.cpusAlloc / node.cpusTotal : 0} tone="neutral" label="{node.name} CPUs in use" />
                <span>{node.cpusAlloc}/{node.cpusTotal}</span>
              </span>
            </td>
            <td class="px-1.5 py-2 align-middle text-muted tabular-nums">
              <span class="block whitespace-nowrap">{bytes(node.memoryFreeBytes)}</span>
              <span class="block text-[11px] whitespace-nowrap text-faint">of {bytes(node.memoryTotalBytes)}</span>
            </td>
            <td class="px-1.5 py-2 align-middle">
              {#if node.freeGpus.length === 0}
                <span class="text-[12px] whitespace-nowrap text-faint">none free</span>
              {:else}
                <span class="flex flex-wrap gap-1">
                  {#each node.freeGpus as gpu (gpu.label)}<Badge tone="success">{gpu.label} × {gpu.free}</Badge>{/each}
                </span>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</Panel>
