<script lang="ts">
  // A substep's state as a small coloured pill, turning while its agent works.
  import type { SubstepState } from "$lib/ipc/bindings";
  import Spinner from "$lib/ui/Spinner.svelte";
  import { toneSoft } from "$lib/ui/tone";
  import { substepLook } from "./substep";

  let { status, label, small = false }: { status: SubstepState; label: string; small?: boolean } = $props();
  const look = $derived(substepLook[status]);
</script>

<span
  class="inline-flex max-w-full items-center gap-1.5 rounded-full font-medium whitespace-nowrap {toneSoft[look.tone]} {small
    ? 'h-5 px-2 text-[11px]'
    : 'h-6 px-2.5 text-[12px]'}"
  title={label}
>
  {#if look.working}
    <Spinner size={small ? 9 : 11} />
  {:else}
    <look.icon size={small ? 11 : 13} strokeWidth={2.25} />
  {/if}
  <span class="truncate">{label}</span>
</span>
