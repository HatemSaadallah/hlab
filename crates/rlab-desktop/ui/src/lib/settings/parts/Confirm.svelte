<script lang="ts">
  // Asks before something that cannot be taken back. The safe choice has focus.
  import { AlertDialog } from "bits-ui";

  type Props = {
    open: boolean;
    title: string;
    detail: string;
    confirmLabel: string;
    cancelLabel?: string;
    onconfirm: () => void;
  };
  let { open = $bindable(), title, detail, confirmLabel, cancelLabel = "Cancel", onconfirm }: Props = $props();
  let cancel = $state<HTMLButtonElement | null>(null);
</script>

<AlertDialog.Root bind:open>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="settings-fade fixed inset-0 z-[60] bg-bg/60 backdrop-blur-[2px]" />
    <AlertDialog.Content
      onOpenAutoFocus={(event) => {
        event.preventDefault();
        cancel?.focus();
      }}
      class="settings-pop fixed top-1/2 left-1/2 z-[61] w-[min(420px,calc(100vw-32px))] -translate-x-1/2 -translate-y-1/2 rounded-panel border border-line-strong bg-surface p-5 shadow-panel"
    >
      <AlertDialog.Title class="text-[14px] font-semibold">{title}</AlertDialog.Title>
      <AlertDialog.Description class="mt-1.5 text-[13px] leading-relaxed text-muted">{detail}</AlertDialog.Description>
      <div class="mt-5 flex justify-end gap-2">
        <AlertDialog.Cancel
          bind:ref={cancel}
          class="inline-flex h-8.5 items-center rounded-lg border border-line bg-surface-2 px-3.5 text-[13px] font-medium hover:border-line-strong hover:bg-surface-3"
        >
          {cancelLabel}
        </AlertDialog.Cancel>
        <AlertDialog.Action
          onclick={() => {
            open = false;
            onconfirm();
          }}
          class="inline-flex h-8.5 items-center rounded-lg border border-danger/30 bg-danger/12 px-3.5 text-[13px] font-medium text-danger hover:bg-danger/20"
        >
          {confirmLabel}
        </AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
