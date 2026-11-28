<script lang="ts">
  // A thin meter. `share` is 0 to 1; the tone says whether that is fine.
  import type { Tone } from "$lib/ipc/bindings";
  import { toneDot } from "$lib/ui/tone";
  import { tone as toneOf } from "./format";

  let { share, tone = "neutral", label, class: extra = "" }: { share: number; tone?: Tone; label: string; class?: string } = $props();
  const percent = $derived(Math.round(Math.min(1, Math.max(0, share || 0)) * 100));
</script>

<div class="h-1.5 overflow-hidden rounded-full bg-surface-3 {extra}" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
  <div class="h-full rounded-full transition-[width] duration-500 ease-out {toneDot[toneOf[tone]]}" style:width="{percent}%"></div>
</div>
