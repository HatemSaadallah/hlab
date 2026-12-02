<script lang="ts">
  // The right-click menu for the selected substeps. Each item says how many of them it
  // applies to and is unavailable when none fit.
  import { ChevronRight, Copy, History, Play, ShieldCheck, Square } from "@lucide/svelte";
  import { DropdownMenu } from "bits-ui";
  import { copy } from "$lib/compute/actions";
  import { commands, type BackendChoice, type SelectionAction, type SelectionOptions } from "$lib/ipc/bindings";
  import { ui } from "$lib/shell/ui.svelte";
  import { clearSelection, selection } from "./selection.svelte";

  let { onresult }: { onresult: (text: string, error: boolean) => void } = $props();
  let options = $state<SelectionOptions | null>(null);

  const open = $derived(selection.menu !== null);
  const anchor = $derived(
    selection.menu ? { getBoundingClientRect: () => new DOMRect(selection.menu!.x, selection.menu!.y, 0, 0) } : null,
  );

  // Ask what the selection allows each time the menu opens.
  $effect(() => {
    if (!selection.menu) return;
    const ids = [...selection.ids];
    options = null;
    void commands.selectionOptions(ids).then((result) => {
      if (result.status === "ok") options = result.data;
      else onresult(result.error, true);
    });
  });

  const many = (n: number) => (n === 1 ? "1" : `${n}`);
  const item =
    "flex h-8 cursor-default items-center gap-2.5 rounded-md px-2.5 text-[13px] outline-none select-none data-highlighted:bg-surface-3 data-disabled:opacity-45";
  const backends: { id: BackendChoice; label: string }[] = [
    { id: "claude", label: "Claude" },
    { id: "codex", label: "Codex" },
    { id: "agy", label: "AGY" },
  ];

  async function act(action: SelectionAction) {
    const result = await commands.selectionAct([...selection.ids], action);
    onresult(result.status === "ok" ? result.data : result.error, result.status === "error");
  }

  async function copyNames() {
    const problem = await copy((options?.titles ?? []).join("\n"));
    onresult(problem ?? "Copied the names.", Boolean(problem));
  }

  function openRuns() {
    const first = selection.ids[0];
    if (!first) return;
    void commands.selectCard(first);
    ui.tab = "runs";
    clearSelection();
  }
</script>

<DropdownMenu.Root {open} onOpenChange={(next) => !next && (selection.menu = null)}>
  <DropdownMenu.Portal>
    <DropdownMenu.Content customAnchor={anchor} align="start" sideOffset={2} class="z-50 w-64 rounded-lg border border-line bg-surface-2 p-1 shadow-panel">
      <div class="px-2.5 pt-1.5 pb-2">
        <p class="text-[12.5px] font-semibold">{selection.ids.length === 1 ? "1 substep" : `${selection.ids.length} substeps`}</p>
        {#if options}<p class="line-clamp-2 text-[11.5px] text-faint">{options.titles.join(", ")}</p>{/if}
      </div>
      <DropdownMenu.Separator class="my-1 h-px bg-line" />
      <DropdownMenu.Item class={item} disabled={!options || options.canStart.length === 0} onSelect={() => act({ kind: "start" })}>
        <Play size={14} class="text-accent" /><span class="flex-1">Start</span><span class="text-[11.5px] text-faint">{options ? `${many(options.canStart.length)} can start` : "…"}</span>
      </DropdownMenu.Item>
      <DropdownMenu.Item class={item} disabled={!options || options.canStop.length === 0} onSelect={() => act({ kind: "stop" })}>
        <Square size={14} class="text-muted" /><span class="flex-1">Stop</span><span class="text-[11.5px] text-faint">{options ? `${many(options.canStop.length)} running` : "…"}</span>
      </DropdownMenu.Item>
      <DropdownMenu.Sub>
        <DropdownMenu.SubTrigger class={item}><span class="w-3.5"></span><span class="flex-1">Run on</span><ChevronRight size={13} class="text-faint" /></DropdownMenu.SubTrigger>
        <DropdownMenu.SubContent class="z-50 w-44 rounded-lg border border-line bg-surface-2 p-1 shadow-panel" sideOffset={4}>
          {#each backends as backend (backend.id)}
            <DropdownMenu.Item class={item} onSelect={() => act({ kind: "run-on", backend: backend.id })}>{backend.label}</DropdownMenu.Item>
          {/each}
          <p class="px-2.5 py-1.5 text-[11px] text-faint">A working agent moves when its turn ends.</p>
        </DropdownMenu.SubContent>
      </DropdownMenu.Sub>
      <DropdownMenu.Separator class="my-1 h-px bg-line" />
      <DropdownMenu.Item class={item} disabled={!options || options.canCheck.length === 0} onSelect={() => act({ kind: "check-again" })}>
        <ShieldCheck size={14} class="text-muted" /><span class="flex-1">Check again</span><span class="text-[11.5px] text-faint">{options && options.canCheck.length > 0 ? `${many(options.canCheck.length)} in review` : "none in review"}</span>
      </DropdownMenu.Item>
      <DropdownMenu.Separator class="my-1 h-px bg-line" />
      <DropdownMenu.Item class={item} onSelect={openRuns}><History size={14} class="text-muted" />Open {selection.ids.length > 1 ? "the first one's" : "its"} runs</DropdownMenu.Item>
      <DropdownMenu.Item class={item} disabled={!options} onSelect={copyNames}><Copy size={14} class="text-muted" />Copy names</DropdownMenu.Item>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
