<script lang="ts">
  // Asks before something that cannot be undone. Escape or the first button keeps things.
  import { AlertDialog } from "bits-ui";
  import Button from "$lib/ui/Button.svelte";

  type Props = {
    open: boolean;
    title: string;
    detail: string;
    confirm: string;
    keep: string;
    onconfirm: () => void;
  };
  let { open = $bindable(), title, detail, confirm, keep, onconfirm }: Props = $props();
</script>

<AlertDialog.Root bind:open>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="fixed inset-0 z-40 bg-black/50 backdrop-blur-[2px]" />
    <AlertDialog.Content
      class="fixed top-1/2 left-1/2 z-50 w-[min(420px,calc(100vw-32px))] -translate-x-1/2 -translate-y-1/2 rounded-panel border border-line bg-surface p-5 shadow-panel"
    >
      <AlertDialog.Title class="text-[15px] font-semibold">{title}</AlertDialog.Title>
      <AlertDialog.Description class="mt-1.5 text-[13px] leading-relaxed text-muted">{detail}</AlertDialog.Description>
      <div class="mt-5 flex justify-end gap-2">
        <AlertDialog.Cancel>
          {#snippet child({ props })}<Button {...props} variant="ghost">{keep}</Button>{/snippet}
        </AlertDialog.Cancel>
        <AlertDialog.Action onclick={onconfirm}>
          {#snippet child({ props })}<Button {...props} variant="danger">{confirm}</Button>{/snippet}
        </AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
