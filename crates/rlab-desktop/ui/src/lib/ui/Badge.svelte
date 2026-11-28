<script lang="ts">
  import type { Snippet } from "svelte";
  import { toneSoft, type Tone } from "./tone";

  let { tone = "neutral", children, class: extra = "" }: { tone?: Tone; children?: Snippet; class?: string } = $props();
</script>

<span class="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11.5px] font-medium whitespace-nowrap {toneSoft[tone]} {extra}">
  {@render children?.()}
</span>
