<script lang="ts">
  // This computer: its NVIDIA GPUs, memory, and the disk the project is on.
  import { Gpu, Laptop } from "@lucide/svelte";
  import type { LocalDetail, Usage } from "$lib/ipc/bindings";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Panel from "$lib/ui/Panel.svelte";
  import { toneText } from "$lib/ui/tone";
  import Bar from "./Bar.svelte";
  import DetailHeader from "./DetailHeader.svelte";
  import { bytes, tone } from "./format";
  import ReadProblem from "./ReadProblem.svelte";
  import { useTab } from "./tab";

  let { detail }: { detail: LocalDetail } = $props();
  const tab = useTab();
  const share = (part: number | null, whole: number | null) => (part && whole ? part / whole : 0);
</script>

{#snippet usage(label: string, use: Usage, hint: string)}
  {@const free = (use.totalBytes ?? 0) - (use.usedBytes ?? 0)}
  <div class="space-y-1.5">
    <p class="flex items-baseline gap-2 text-[12.5px]">
      <span class="flex-1 font-medium">{label}</span>
      <span class="tabular-nums"><span class={toneText[tone[use.tone]]}>{bytes(free)}</span> <span class="text-muted">free of {bytes(use.totalBytes)}</span></span>
    </p>
    <Bar share={share(use.usedBytes, use.totalBytes)} tone={use.tone} label="{label} used" />
    <p class="text-[11.5px] text-faint">{hint}</p>
  </div>
{/snippet}

<DetailHeader icon={Laptop} title="This computer" checkedAt={detail.read.checkedAt} reading={detail.read.state === "reading"} onrefresh={() => tab.refresh("local")}>
  {#snippet meta()}<span>Runs with target “local” use this machine.</span><span class="text-faint">·</span>{/snippet}
</DetailHeader>

{#if detail.data}
  {@const data = detail.data}
  <Panel title="GPUs">
    {#if data.gpus.length === 0}
      <EmptyState icon={Gpu} title="No NVIDIA GPU found" detail="nvidia-smi gave nothing, so runs here use the CPU." />
    {:else}
      <ul class="space-y-4">
        {#each data.gpus as gpu, index (index)}
          <li class="space-y-2">
            <p class="flex flex-wrap items-baseline gap-x-3 text-[13px]">
              <span class="font-medium">{gpu.name}</span>
              <span class="text-[12px] text-muted tabular-nums">
                {#if gpu.temperatureC != null}{gpu.temperatureC.toFixed(0)} °C{/if}
                {#if gpu.powerW != null} · {gpu.powerW.toFixed(0)} W{/if}
              </span>
            </p>
            <div class="grid grid-cols-2 gap-x-6 gap-y-1 text-[12px]">
              <span class="text-muted">Busy <span class="text-text tabular-nums">{(gpu.busyPercent ?? 0).toFixed(0)}%</span></span>
              <span class="text-muted">Memory <span class="text-text tabular-nums">{bytes(gpu.memoryUsedBytes)}</span> of {bytes(gpu.memoryTotalBytes)}</span>
              <Bar share={(gpu.busyPercent ?? 0) / 100} tone="neutral" label="GPU busy" />
              <Bar share={share(gpu.memoryUsedBytes, gpu.memoryTotalBytes)} tone="neutral" label="GPU memory used" />
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </Panel>
  <Panel title="Memory and disk">
    <div class="grid gap-5 @2xl:grid-cols-2">
      {#if data.memory}{@render usage("Memory", data.memory, "Available to new programs, counting what the system can free.")}{/if}
      {@render usage("Disk", data.disk, data.lowDisk ? "Under 10 GB left on the project's drive: runs that save checkpoints may fail." : "The drive this project is on.")}
    </div>
  </Panel>
{:else}
  <ReadProblem read={detail.read} what="this computer" via="" vpn={null} onretry={() => tab.refresh("local")} />
{/if}
