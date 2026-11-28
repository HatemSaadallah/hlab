<script lang="ts">
  // What the partition has free right now, at a glance: GPUs by type, CPUs, memory, queue.
  import { Cpu, Gpu, Hourglass, MemoryStick } from "@lucide/svelte";
  import type { Component, Snippet } from "svelte";
  import type { Capacity } from "$lib/ipc/bindings";
  import { toneText } from "$lib/ui/tone";
  import Bar from "./Bar.svelte";
  import { bytes, tone } from "./format";

  let { capacity, partition }: { capacity: Capacity; partition: string } = $props();
  const share = (free: number, total: number) => (total > 0 ? free / total : 0);
</script>

{#snippet tile(icon: Component, title: string, body: Snippet)}
  {@const Icon = icon}
  <div class="flex flex-col gap-2 rounded-panel border border-line bg-surface p-4 shadow-panel">
    <p class="flex items-center gap-1.5 text-[12px] text-muted"><Icon size={13} /> {title}</p>
    {@render body()}
  </div>
{/snippet}

{#snippet gpus()}
  <p class="tabular-nums">
    <span class="text-[22px] font-semibold tracking-tight {toneText[tone[capacity.gpus.tone]]}">{capacity.gpus.free}</span>
    <span class="text-[12.5px] text-muted">free of {capacity.gpus.total}</span>
  </p>
  <Bar share={share(capacity.gpus.free, capacity.gpus.total)} tone={capacity.gpus.tone} label="GPUs free" />
  {#if capacity.gpuTypes.length > 0}
    <ul class="mt-1 space-y-1.5" aria-label="Free GPUs by type">
      {#each capacity.gpuTypes as gpu (gpu.label)}
        <li class="grid grid-cols-[minmax(0,1fr)_56px_auto] items-center gap-2 text-[12px]">
          <span class="truncate font-mono text-[11.5px]" title={gpu.label}>{gpu.label}</span>
          <Bar share={share(gpu.free, gpu.total)} tone={gpu.tone} label="{gpu.label} free" />
          <span class="text-right text-muted tabular-nums"><span class={toneText[tone[gpu.tone]]}>{gpu.free}</span>/{gpu.total}</span>
        </li>
      {/each}
    </ul>
  {/if}
  <p class="mt-auto pt-1 text-[11.5px] text-faint">partition {partition || "default"}</p>
{/snippet}

{#snippet cpus()}
  <p class="tabular-nums">
    <span class="text-[22px] font-semibold tracking-tight {toneText[tone[capacity.cpus.tone]]}">{capacity.cpus.free}</span>
    <span class="text-[12.5px] text-muted">free of {capacity.cpus.total}</span>
  </p>
  <Bar share={share(capacity.cpus.free, capacity.cpus.total)} tone={capacity.cpus.tone} label="CPUs free" />
  <p class="mt-auto pt-1 text-[11.5px] text-faint">across {capacity.nodes} {capacity.nodes === 1 ? "node" : "nodes"}</p>
{/snippet}

{#snippet memory()}
  <p class="tabular-nums">
    <span class="text-[22px] font-semibold tracking-tight {toneText[tone[capacity.memoryTone]]}">{bytes(capacity.memoryFreeBytes)}</span>
    <span class="text-[12.5px] text-muted">free</span>
  </p>
  <Bar share={share(capacity.memoryFreeBytes ?? 0, capacity.memoryTotalBytes ?? 0)} tone={capacity.memoryTone} label="Memory free" />
  <p class="mt-auto pt-1 text-[11.5px] text-faint">of {bytes(capacity.memoryTotalBytes)} the scheduler can hand out</p>
{/snippet}

{#snippet queue()}
  <p class="text-[13px] tabular-nums">
    <span class="text-[22px] font-semibold tracking-tight">{capacity.running}</span> <span class="text-muted">running</span>
    <span class="text-faint">·</span>
    <span class="text-[22px] font-semibold tracking-tight">{capacity.waiting}</span> <span class="text-muted">waiting</span>
  </p>
  {#if capacity.waitReasons.length > 0}
    <ul class="space-y-1 text-[12px]" aria-label="Why jobs wait">
      {#each capacity.waitReasons as why (why.reason)}
        <li class="flex items-baseline gap-2">
          <span class="min-w-0 flex-1 truncate text-muted" title={why.reason}>{why.reason}</span>
          <span class="tabular-nums">{why.count}</span>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="text-[12px] text-muted">Nothing is waiting on this partition.</p>
  {/if}
{/snippet}

<section aria-label="Free capacity" class="grid grid-cols-2 gap-3 @3xl:grid-cols-4">
  {@render tile(Gpu, "GPUs", gpus)}
  {@render tile(Cpu, "CPUs", cpus)}
  {@render tile(MemoryStick, "Memory", memory)}
  {@render tile(Hourglass, "Queue", queue)}
</section>
