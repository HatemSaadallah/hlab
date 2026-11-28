<script lang="ts">
  // While the planner reads the request: what is happening, and a faint outline of the
  // review that will appear.
  import { Sparkles } from "@lucide/svelte";
  import Button from "$lib/ui/Button.svelte";

  let { ondiscard }: { ondiscard: () => void } = $props();
</script>

<div class="flex flex-1 flex-col items-center px-6 pt-16 text-center">
  <div class="relative grid size-14 place-items-center">
    <span class="absolute inset-0 animate-ping rounded-full bg-agent/20 [animation-duration:2.4s]"></span>
    <span class="relative grid size-12 place-items-center rounded-full bg-agent/15 text-agent"><Sparkles size={22} /></span>
  </div>
  <h2 class="mt-5 text-[17px] font-semibold tracking-tight">Planning</h2>
  <p class="mt-1.5 max-w-md text-[13px] leading-relaxed text-muted">
    The planner is reading your request and the project. Its proposed workflow appears here for you to review. Nothing runs until you approve it.
  </p>
  <div class="mt-8 w-full max-w-lg space-y-2 opacity-60" aria-hidden="true">
    {#each [0.9, 0.7, 0.8] as width, index (index)}
      <div class="flex items-center gap-3 rounded-lg border border-dashed border-line px-4 py-3">
        <span class="size-4 rounded border border-line"></span>
        <span class="h-2.5 animate-pulse rounded-full bg-surface-3" style:width="{width * 70}%" style:animation-delay="{index * 180}ms"></span>
      </div>
    {/each}
  </div>
  <Button class="mt-8" size="sm" variant="ghost" onclick={ondiscard}>Discard this plan</Button>
</div>
