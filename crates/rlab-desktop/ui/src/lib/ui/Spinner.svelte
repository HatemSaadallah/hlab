<script lang="ts">
  // A small ring that turns while something is happening. Decorative: the text next to it
  // says what is happening.
  let { size = 12, class: extra = "" }: { size?: number; class?: string } = $props();
</script>

<span
  aria-hidden="true"
  class="inline-block shrink-0 animate-spin rounded-full border-[1.5px] border-current border-r-transparent {extra}"
  style:width="{size}px"
  style:height="{size}px"
></span>
