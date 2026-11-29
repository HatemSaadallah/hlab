<script lang="ts" generics="P extends Record<string, unknown>">
  // A part of the window loaded the first time it is shown, so the app starts by parsing
  // only what its first screen needs. The loaded module is kept for later showings.
  import type { Component } from "svelte";
  import Skeleton from "./Skeleton.svelte";

  type Props = { load: () => Promise<{ default: Component<P> }>; props?: P; quiet?: boolean };
  let { load, props, quiet = false }: Props = $props();

  const loading = $derived(load());
</script>

{#await loading}
  {#if !quiet}<div class="space-y-3 p-5"><Skeleton class="h-6 w-48" /><Skeleton class="h-32" /></div>{/if}
{:then module}
  {@const View = module.default}
  <View {...props ?? ({} as P)} />
{:catch error}
  <p role="alert" class="p-5 text-[13px] text-danger">This part of the window could not load: {String(error)}</p>
{/await}
