<script lang="ts">
  import { toneText, type Tone } from "$lib/ui/tone";

  let { tone = "neutral", size = 14 }: { tone?: Tone; size?: number } = $props();
</script>

<span
  class="inline-block shrink-0 animate-spin rounded-full border-2 border-current border-r-transparent {toneText[tone]}"
  style:width="{size}px"
  style:height="{size}px"
  aria-hidden="true"
></span>
