<script lang="ts">
  import { toneDot, type Tone } from "./tone";

  /** `pulse` marks something that is happening right now. */
  let { tone = "neutral", pulse = false }: { tone?: Tone; pulse?: boolean } = $props();
</script>

<span class="relative inline-flex size-2 shrink-0">
  {#if pulse}
    <span class="absolute inset-0 animate-ping rounded-full opacity-60 {toneDot[tone]}"></span>
  {/if}
  <span class="relative size-2 rounded-full {toneDot[tone]}"></span>
</span>
